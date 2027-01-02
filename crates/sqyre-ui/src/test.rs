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
    Tab,
    Delete,
    ArrowUp,
    ArrowDown,
    ArrowRight,
    ArrowLeft,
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
            TestKey::Tab => egui::Key::Tab,
            TestKey::Delete => egui::Key::Delete,
            TestKey::ArrowUp => egui::Key::ArrowUp,
            TestKey::ArrowDown => egui::Key::ArrowDown,
            TestKey::ArrowRight => egui::Key::ArrowRight,
            TestKey::ArrowLeft => egui::Key::ArrowLeft,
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

/// Every filled rect that shows, in drawing order, with its colour.
pub(crate) fn fills(shapes: &[egui::epaint::ClippedShape]) -> Vec<(egui::Rect, egui::Color32)> {
    fn collect(
        shape: &egui::Shape,
        clip: egui::Rect,
        fills: &mut Vec<(egui::Rect, egui::Color32)>,
    ) {
        match shape {
            egui::Shape::Rect(shape) => fills.push((shape.rect.intersect(clip), shape.fill)),
            egui::Shape::Vec(shapes) => {
                shapes.iter().for_each(|shape| collect(shape, clip, fills));
            }
            _ => {}
        }
    }
    let mut fills = Vec::new();
    for clipped in shapes {
        collect(&clipped.shape, clipped.clip_rect, &mut fills);
    }
    fills.retain(|(rect, _)| rect.is_positive());
    fills
}

/// Drives one fixture app headlessly: frames, clicks, label queries
/// and screenshots, with the real shell frame loop.
pub struct Harness<A: App> {
    inner: egui_kittest::Harness<'static, Fixture<A>>,
}

/// Whether a line of `galley` ends inside a word that a line `width` wide
/// would hold.
fn breaks_a_word(galley: &egui::Galley, width: f32) -> bool {
    galley.rows.windows(2).any(|lines| {
        let [line, next] = lines else { return false };
        let (before, after) = (line.text(), next.text());
        let part = |text: &str| text.chars().all(|letter| letter.is_alphanumeric());
        let last = before.rsplit(' ').next().unwrap_or("");
        let first = after.split(' ').next().unwrap_or("");
        let first = first.trim_end_matches('\u{2026}');
        let whole = !last.is_empty() && !first.is_empty() && part(last) && part(first);
        !line.ends_with_newline && whole && line.size.x + next.size.x < width
    })
}

/// The events egui's window layer makes of a touch, or of the left mouse
/// button.
pub(crate) fn pointer_events(
    finger: bool,
    phase: egui::TouchPhase,
    pos: egui::Pos2,
) -> Vec<egui::Event> {
    let mut events = Vec::new();
    if finger {
        events.push(egui::Event::Touch {
            device_id: egui::TouchDeviceId(0),
            id: egui::TouchId(0),
            phase,
            pos,
            force: None,
        });
    }
    events.push(egui::Event::PointerMoved(pos));
    if phase != egui::TouchPhase::Move {
        events.push(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed: phase == egui::TouchPhase::Start,
            modifiers: egui::Modifiers::NONE,
        });
    }
    if finger && phase == egui::TouchPhase::End {
        events.push(egui::Event::PointerGone);
    }
    events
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

    /// `app` on a phone held upright.
    pub fn on_phone(app: A) -> Self {
        let mut harness = Self::with_size(app, [411.0, 914.0]);
        harness.inner.ctx.set_os(egui::os::OperatingSystem::Android);
        // Drawn once already, as on a desktop.
        harness.inner.state_mut().shell = Shell::default();
        harness.run_steps(4);
        harness
    }

    /// Put a finger down at `pos` and hold it there for `steps` frames of
    /// a quarter second: more than three are longer than a tap.
    pub fn finger_down(&mut self, pos: [f32; 2], steps: usize) {
        self.touch(egui::TouchPhase::Start, pos, steps);
    }

    /// Move the finger that is down to `pos` and hold it there for `steps`
    /// frames.
    pub fn finger_moves(&mut self, pos: [f32; 2], steps: usize) {
        self.touch(egui::TouchPhase::Move, pos, steps);
    }

    /// Lift the finger at `pos`.
    pub fn finger_lifts(&mut self, pos: [f32; 2]) {
        self.touch(egui::TouchPhase::End, pos, 3);
    }

    /// Drag from `from` to `to` with a finger, or with the left mouse
    /// button, and rest there before letting go, so nothing slides on.
    pub fn drag(&mut self, finger: bool, from: [f32; 2], to: [f32; 2]) {
        let (from, to) = (egui::Pos2::from(from), egui::Pos2::from(to));
        self.press(finger, egui::TouchPhase::Start, from.into(), 1);
        for part in [0.05, 0.25, 0.5, 0.75, 1.0] {
            let pos = from.lerp(to, part);
            self.press(finger, egui::TouchPhase::Move, pos.into(), 1);
        }
        self.run_steps(2);
        self.press(finger, egui::TouchPhase::End, to.into(), 3);
    }

    fn touch(&mut self, phase: egui::TouchPhase, pos: [f32; 2], steps: usize) {
        self.press(true, phase, pos, steps);
    }

    fn press(&mut self, finger: bool, phase: egui::TouchPhase, pos: [f32; 2], steps: usize) {
        let events = pointer_events(finger, phase, pos.into());
        self.inner.input_mut().events.extend(events);
        self.run_steps(steps);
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

    /// Open the form's first Advanced group, when it has one, whatever
    /// its title counts as changed.
    pub fn open_advanced(&mut self) {
        let title = self
            .inner
            .query_all_by_label_contains(crate::walk::ADVANCED)
            .find_map(|node| egui_kittest::kittest::NodeT::accesskit_node(&node).label());
        if let Some(title) = title {
            self.click_label(&title);
            self.run_steps(2);
        }
    }

    /// [`Self::open_advanced`] for every group that shows.
    pub fn open_all_advanced(&mut self) {
        let groups = self
            .inner
            .query_all_by_label_contains(crate::walk::ADVANCED);
        for group in groups {
            group.click_accesskit();
        }
        self.run_steps(3);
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

    /// Turn the wheel up by `points` over the largest node whose label
    /// contains `needle`; panics when absent.
    pub fn wheel_largest_label_containing(&mut self, needle: &str, points: f32) {
        let pos = self.largest_center(needle);
        let events = &mut self.inner.input_mut().events;
        events.push(egui::Event::PointerMoved(pos));
        self.run_steps(1);
        let events = &mut self.inner.input_mut().events;
        events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, points),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::NONE,
        });
        self.run_steps(12);
    }

    /// The same click with the platform command modifier held, which
    /// adds a tree's row to its selection or takes it out.
    pub fn command_click_largest_label_containing(&mut self, needle: &str) {
        self.pointer_click_with(needle, egui::Modifiers::COMMAND);
    }

    fn largest_center(&self, needle: &str) -> egui::Pos2 {
        self.inner
            .query_all_by_label_contains(needle)
            .map(|node| node.rect())
            .max_by(|a, b| (a.width() * a.height()).total_cmp(&(b.width() * b.height())))
            .unwrap_or_else(|| panic!("no node labelled containing {needle:?}"))
            .center()
    }

    fn pointer_click_with(&mut self, needle: &str, modifiers: egui::Modifiers) {
        let pos = self.largest_center(needle);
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
        self.clicks_at(pos, egui::PointerButton::Primary, 2);
    }

    /// Move the pointer to `pos`, over whatever is there, in one frame.
    pub fn hover_at(&mut self, pos: [f32; 2]) {
        let moved = egui::Event::PointerMoved(egui::Pos2::from(pos));
        self.inner.input_mut().events.push(moved);
        self.run_steps(1);
    }

    /// Click at `pos`, on whatever is there.
    pub fn click_at(&mut self, pos: [f32; 2]) {
        self.clicks_at(pos, egui::PointerButton::Primary, 1);
    }

    /// Right-click at `pos`, on whatever is there.
    pub fn secondary_click_at(&mut self, pos: [f32; 2]) {
        self.clicks_at(pos, egui::PointerButton::Secondary, 1);
    }

    /// Move the pointer to `pos` in one frame, and click `times` in the
    /// next.
    fn clicks_at(&mut self, pos: [f32; 2], button: egui::PointerButton, times: usize) {
        self.hover_at(pos);
        let pos = egui::Pos2::from(pos);
        for pressed in [true, false].repeat(times) {
            let events = &mut self.inner.input_mut().events;
            events.push(egui::Event::PointerButton {
                pos,
                button,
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

    /// Click the button of the picker labelled `label`, which the words
    /// beside it share, and run the frames its popup opens in.
    pub fn open_picker(&mut self, label: &str) {
        self.open_nth_picker(label, 0);
    }

    /// [`Self::open_picker`] of the `n`th so labelled, from the top.
    pub fn open_nth_picker(&mut self, label: &str, n: usize) {
        self.nth_picker(label, n).scroll_to_me();
        self.inner.run();
        self.nth_picker(label, n).click_accesskit();
        self.run_steps(3);
    }

    fn nth_picker<'a>(&'a self, label: &'a str, n: usize) -> egui_kittest::Node<'a> {
        let role = egui::accesskit::Role::ComboBox;
        self.inner
            .query_all_by_role_and_label(role, label)
            .nth(n)
            .unwrap_or_else(|| panic!("no picker #{n} labelled {label:?}"))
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

    /// Type `text` into what has the keyboard.
    pub fn type_text(&mut self, text: &str) {
        let events = &mut self.inner.input_mut().events;
        events.push(egui::Event::Text(text.to_string()));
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

    /// The rect of the text box labelled `label`, whose icon carries the
    /// same name.
    pub fn text_box_rect(&self, label: &str) -> [f32; 4] {
        let rect = self.rect_of(egui::Role::TextInput, label);
        [rect.min.x, rect.min.y, rect.max.x, rect.max.y]
    }

    /// Give the node labelled `label` the keyboard focus, as a
    /// Tab or click into it would.
    pub fn focus_label(&mut self, label: &str) {
        self.with_node(label, |node| node.focus());
        self.inner.run();
    }

    /// Whether a node labelled `label` holds keyboard focus.
    pub fn label_is_focused(&self, label: &str) -> bool {
        self.inner
            .query_all_by_label(label)
            .any(|node| node.is_focused())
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

    /// Whether `text` was drawn: what a control shows that is not its
    /// accessible name, as a drop-down's chosen value.
    pub fn draws_text(&self, text: &str) -> bool {
        self.draws_text_where(|drawn| drawn == text)
    }

    /// Whether some drawn text passes `test`.
    pub fn draws_text_where(&self, test: impl Fn(&str) -> bool) -> bool {
        fn draws(shape: &egui::Shape, test: &dyn Fn(&str) -> bool) -> bool {
            match shape {
                egui::Shape::Text(drawn) => test(drawn.galley.text()),
                egui::Shape::Vec(shapes) => shapes.iter().any(|shape| draws(shape, test)),
                _ => false,
            }
        }
        let shapes = &self.inner.output().shapes;
        shapes.iter().any(|clipped| draws(&clipped.shape, &test))
    }

    /// The dark stripes that show (`layout.md`), as
    /// `[left, top, right, bottom]`.
    pub fn stripes(&self) -> Vec<[f32; 4]> {
        self.filled(self.inner.ctx.global_style().visuals.faint_bg_color)
    }

    /// The blocks behind the open groups of a grouped list (`lists.md`) in
    /// the brand's accent, the outer before those inside it, as
    /// `[left, top, right, bottom]`.
    pub fn group_blocks(&self) -> Vec<[f32; 4]> {
        let tint = sqyre_theme::Palette::brand().accent_wash;
        self.filled(crate::shell::to_egui_color(tint))
    }

    /// What is filled in `color`, in the order painted.
    fn filled(&self, color: egui::Color32) -> Vec<[f32; 4]> {
        let fills = fills(&self.inner.output().shapes).into_iter();
        fills
            .filter(|(_, fill)| *fill == color)
            .map(|(r, _)| [r.min.x, r.min.y, r.max.x, r.max.y])
            .collect()
    }

    /// Whether each of `labels` stands on a dark stripe (`layout.md`): the
    /// last one so named, which is in the surface on top.
    pub fn on_stripes(&self, labels: &[&str]) -> Vec<bool> {
        let style = self.inner.ctx.global_style();
        let visuals = &style.visuals;
        let fills = fills(&self.inner.output().shapes);
        let on_stripe = |label: &&str| {
            let rects = self.label_rects(label);
            let rect = rects.last().unwrap_or_else(|| panic!("{label} shows"));
            let at = egui::pos2(rect[0] + 1.0, (rect[1] + rect[3]) / 2.0);
            // What a panel or popup covers is not under the label.
            let under = fills.iter().filter(|(rect, _)| rect.contains(at));
            under.fold(false, |dark, (_, fill)| {
                let covers = *fill == visuals.panel_fill || *fill == visuals.window_fill;
                *fill == visuals.faint_bg_color || (dark && !covers)
            })
        };
        labels.iter().map(on_stripe).collect()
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

    /// The x of each vertical line crossing the centre height of `row`
    /// (`[left, top, right, bottom]`).
    pub fn lines_across(&self, row: [f32; 4]) -> Vec<f32> {
        let centre = (row[1] + row[3]) / 2.0;
        self.lines()
            .filter(|[a, b]| a.x == b.x && a.y < centre && centre < b.y)
            .map(|[a, _]| a.x)
            .collect()
    }

    /// The y of each horizontal line over or under the centre of `row`
    /// (`[left, top, right, bottom]`).
    pub fn lines_along(&self, row: [f32; 4]) -> Vec<f32> {
        let centre = (row[0] + row[2]) / 2.0;
        self.lines()
            .filter(|[a, b]| a.y == b.y && a.x < centre && centre < b.x)
            .map(|[a, _]| a.y)
            .collect()
    }

    fn lines(&self) -> impl Iterator<Item = [egui::Pos2; 2]> + '_ {
        let shapes = self.inner.output().shapes.iter();
        shapes.filter_map(|clipped| match &clipped.shape {
            egui::Shape::LineSegment { points, .. } => Some(*points),
            _ => None,
        })
    }

    /// Draw at `ppp` pixels per point, as a scaled display does.
    pub fn set_pixels_per_point(&mut self, ppp: f32) {
        self.inner.ctx.set_pixels_per_point(ppp);
    }

    /// Every scrollbar on the last frame: left, top, right, bottom.
    pub fn scrollbar_rects(&self) -> Vec<[f32; 4]> {
        self.inner
            .query_all_by_role(egui::accesskit::Role::ScrollBar)
            .map(|node| {
                let r = node.rect();
                [r.min.x, r.min.y, r.max.x, r.max.y]
            })
            .collect()
    }

    /// Those of [`Self::scrollbar_rects`] that scroll sideways.
    pub fn sideways_scrollbar_rects(&self) -> Vec<[f32; 4]> {
        let mut bars = self.scrollbar_rects();
        bars.retain(|bar| bar[2] - bar[0] > bar[3] - bar[1]);
        bars
    }

    /// Where the widget of `role` named exactly `label` stands.
    pub(crate) fn rect_of(&self, role: egui::Role, label: &str) -> egui::Rect {
        self.inner.get_by_role_and_label(role, label).rect()
    }

    /// The bordered pairs of the last frame, in drawing order.
    pub(crate) fn pair_frames(&self) -> Vec<egui::Rect> {
        let brand = sqyre_theme::Theme::brand();
        self.framed(brand.palette().control, brand.palette().accent_line)
    }

    /// The rects of the last frame filled with `fill` and outlined in
    /// `line`, in drawing order.
    pub(crate) fn framed(
        &self,
        fill: sqyre_theme::Color,
        line: sqyre_theme::Color,
    ) -> Vec<egui::Rect> {
        self.framed_clips(fill, line)
            .into_iter()
            .map(|(rect, _)| rect)
            .collect()
    }

    /// Those rects with the clip each was drawn under.
    fn framed_clips(
        &self,
        fill: sqyre_theme::Color,
        line: sqyre_theme::Color,
    ) -> Vec<(egui::Rect, egui::Rect)> {
        let fill = crate::shell::to_egui_color(fill);
        let line = crate::shell::to_egui_color(line);
        let shapes = self.inner.output().shapes.iter();
        shapes
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Rect(rect) if rect.fill == fill && rect.stroke.color == line => {
                    Some((rect.rect, clipped.clip_rect))
                }
                _ => None,
            })
            .collect()
    }

    /// The pairs of the fields `label` names, in the form's order.
    pub(crate) fn field_pair_frames(&self, label: &str) -> Vec<egui::Rect> {
        let role = egui::accesskit::Role::Label;
        let icons = self.inner.query_all_by_role_and_label(role, label);
        let frames = self.pair_frames();
        icons
            .filter_map(|icon| {
                // Around the icon where the field shows it alone, else the
                // next one on its line.
                let centre = icon.rect().center();
                let on_line = frames
                    .iter()
                    .copied()
                    .filter(|frame| frame.y_range().contains(centre.y) && frame.right() > centre.x);
                on_line.min_by(|a, b| a.left().total_cmp(&b.left()))
            })
            .collect()
    }

    /// The pair of the field `label` names, for a label the form
    /// shows once.
    pub(crate) fn field_pair_frame(&self, label: &str) -> Option<egui::Rect> {
        match self.field_pair_frames(label)[..] {
            [pair] => Some(pair),
            _ => None,
        }
    }

    /// Where the value of the field named `label` starts and ends, on its
    /// line.
    pub fn value_edges(&self, label: &str) -> [f32; 2] {
        let pair = self.field_pair_frame(label);
        let pair = pair.expect("one value beside the name");
        [pair.left(), pair.right()]
    }

    /// How far into `pair` its text starts, if it holds any beside its
    /// icons.
    #[cfg(test)]
    pub(crate) fn text_inset(&self, pair: egui::Rect) -> Option<f32> {
        let texts = self.inner.output().shapes.iter();
        let starts = texts.filter_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => {
                let icon = |c: char| ('\u{e000}'..='\u{f8ff}').contains(&c);
                let written = !text.galley.text().chars().all(icon);
                let rect = text.galley.rect.translate(text.pos.to_vec2());
                (written && pair.contains(rect.left_center())).then(|| rect.left() - pair.left())
            }
            _ => None,
        });
        starts.min_by(f32::total_cmp)
    }

    /// Where the one open surface of `order` stands: a popup's is the
    /// foreground.
    #[cfg(test)]
    pub(crate) fn surface_rect(&self, order: egui::Order) -> egui::Rect {
        let surface = self.inner.ctx.memory(|m| {
            m.layer_ids()
                .filter(|layer| layer.order == order)
                .find_map(|layer| m.area_rect(layer.id))
        });
        surface.expect("the surface shows")
    }

    /// The whole window.
    pub(crate) fn window(&self) -> egui::Rect {
        self.inner.ctx.viewport_rect()
    }

    /// Whether the open right panel's clip stands on the window's edge,
    /// below the toolbar (`layout.md`).
    fn the_right_panel_clips(&self) -> bool {
        let window = self.window();
        self.inner.output().shapes.iter().any(|clipped| {
            let clip = clipped.clip_rect;
            clip.top() > 1.0
                && clip.width() < window.width() - 2.0
                && clip.height() > window.height() / 4.0
                && clip.left() > window.left() + 2.0
                && clip.right() >= window.right() - 2.0
        })
    }

    /// Whether `clip` is the middle's, under the open right panel
    /// (`layout.md`). The toolbar stays in view.
    fn under_an_open_panel(&self, clip: egui::Rect, rect: egui::Rect) -> bool {
        if !self.the_right_panel_clips() {
            return false;
        }
        // The middle stops at the right panel's strip, and a row that
        // scrolls in its foot at its padding.
        let padding = self.inner.ctx.global_style().spacing.window_margin.sum().x;
        let window = self.window();
        let edge = window.right() - crate::layout::strip_width(window.width()) + 1.0;
        let middle = (edge - padding - 2.0)..=edge;
        clip.top() > 1.0 && middle.contains(&clip.right()) && rect.intersects(clip)
    }

    /// What the last frame's layout got wrong (`layout.md`): text or a
    /// pair cut off at the side of what it stands in, a word broken that
    /// fits a line, one text over another, a pair wider than a value gets,
    /// and pairs closer than a gap.
    /// Ask while no surface stands over the page.
    pub fn layout_faults(&self) -> Vec<String> {
        let mut faults = Vec::new();
        let brand = sqyre_theme::Theme::brand();
        let pairs: Vec<_> = self
            .framed_clips(brand.palette().control, brand.palette().accent_line)
            .into_iter()
            .filter(|(pair, clip)| !self.under_an_open_panel(*clip, *pair))
            .map(|(pair, _)| pair)
            .collect();
        // An editor scrolls its own text.
        let role = egui::accesskit::Role::TextInput;
        let editors: Vec<_> = self.inner.query_all_by_role(role).collect();
        let editors: Vec<_> = editors.iter().map(|node| node.rect().expand(2.0)).collect();
        let row = self.inner.ctx.global_style().spacing.interact_size.y;
        let bars = self.sideways_scrollbar_rects().into_iter();
        let bars: Vec<_> = bars
            .map(|[left, top, right, bottom]| {
                egui::Rect::from_min_max(egui::pos2(left, top), egui::pos2(right, bottom))
            })
            .collect();
        let mut texts: Vec<(egui::Rect, String)> = Vec::new();
        // The opaque badges, such as a count, that stand over the corner of
        // an icon, each with how many of `texts` were there before it. No
        // control is this low.
        let mut badges: Vec<(egui::Rect, usize)> = Vec::new();
        let badge = |shape: &egui::epaint::RectShape| {
            shape.fill.is_opaque() && shape.rect.height() <= sqyre_theme::Size::IconMark.points()
        };
        let window = self.window().width();
        let bar = crate::layout::bar_width(&self.inner.ctx.global_style(), window);
        for clipped in &self.inner.output().shapes {
            let clip = clipped.clip_rect;
            // A strip one row tall that scrolls sideways shows the rest
            // when it is scrolled.
            let scrolled = clip.height() < row * 2.0
                && bars.iter().any(|bar| bar.expand(1.0).intersects(clip));
            let leaves = |rect: egui::Rect| {
                if scrolled {
                    return false;
                }
                rect.left() < clip.left() - 1.0 || rect.right() > clip.right() + 1.0
            };
            match &clipped.shape {
                egui::Shape::Rect(shape) if pairs.contains(&shape.rect) => {
                    if shape.rect.intersects(clip) && leaves(shape.rect) {
                        faults.push(format!("a pair at {:?} is cut off", shape.rect));
                    }
                }
                egui::Shape::Rect(shape) if badge(shape) => {
                    badges.push((shape.rect, texts.len()));
                }
                egui::Shape::Text(text) => {
                    let rect = text.galley.mesh_bounds.translate(text.pos.to_vec2());
                    let edited = editors.iter().any(|editor| editor.contains_rect(clip));
                    if edited
                        || !rect.is_positive()
                        || !rect.intersects(clip)
                        || self.under_an_open_panel(clip, rect)
                    {
                        continue;
                    }
                    let what = text.galley.text();
                    if leaves(rect) {
                        faults.push(format!("{what:?} at {rect:?} is cut off"));
                    }
                    if breaks_a_word(&text.galley, clip.width()) {
                        faults.push(format!("{what:?} at {rect:?} breaks a word"));
                    }
                    // Each line by itself: a text may start after another.
                    for row in &text.galley.rows {
                        let line = row.visuals.mesh_bounds;
                        let line = line.translate(row.pos.to_vec2() + text.pos.to_vec2());
                        let line = line.intersect(clip).shrink(1.0);
                        if !line.is_positive() {
                            continue;
                        }
                        // The copies of a glyph that give it its edge are
                        // one glyph.
                        let edge = sqyre_theme::Line::Hairline.width() * 2.0 + 0.5;
                        let one = |other: &egui::Rect, text: &str| {
                            text == what && (line.center() - other.center()).abs().max_elem() < edge
                        };
                        let on_badge = |at: usize| {
                            let mut over = badges.iter().filter(|(_, before)| at < *before);
                            over.any(|(badge, _)| badge.contains_rect(line))
                        };
                        // In the left bar a small problem mark stands over its
                        // icon with nothing behind it, but never over a count.
                        let bar_mark = what == crate::glyph::WARNING
                            && line.height() <= sqyre_theme::Size::IconMark.points()
                            && line.right() <= bar;
                        let marks = |text: &str| bar_mark && !text.is_ascii();
                        let under = texts.iter().enumerate().filter(|(at, (other, text))| {
                            line.intersects(*other)
                                && !one(other, text)
                                && !on_badge(*at)
                                && !marks(text)
                        });
                        faults.extend(under.map(|(_, (_, under))| {
                            format!("{what:?} at {line:?} is over {under:?}")
                        }));
                        texts.push((line, what.to_owned()));
                    }
                }
                _ => {}
            }
        }
        let style = self.inner.ctx.global_style();
        // A pair is measured in a `Ui`, which a frame of its own has.
        let mut widest = 0.0;
        let measure = egui::Context::default();
        measure.set_global_style(style.clone());
        let mut measured = measure.run_ui(egui::RawInput::default(), |ui| {
            widest = crate::widgets::pair_cap(ui, 1);
        });
        measured.textures_delta.clear();
        let wide = pairs.iter().filter(|pair| pair.width() > widest + 1.0);
        faults.extend(wide.map(|pair| format!("a pair at {pair:?} is too wide")));
        let gap = style.spacing.item_spacing - egui::Vec2::splat(0.5);
        for (index, pair) in pairs.iter().enumerate() {
            let near = pair.expand2(gap);
            let close = pairs[index + 1..]
                .iter()
                .filter(|other| near.intersects(**other));
            faults.extend(close.map(|other| format!("pairs {pair:?} and {other:?} are too close")));
        }
        faults
    }

    /// Keep the last frame as the audit scene `name` in `target/audit`,
    /// when asked to (`SQYRE_AUDIT=1`; rendering needs a GPU adapter).
    pub fn audit_shot(&mut self, name: &str) {
        if !crate::env::audit_requested() {
            return;
        }
        let kept = FsPath::new(env!("CARGO_MANIFEST_DIR")).join("../../target/audit");
        std::fs::create_dir_all(&kept).expect("audit dir");
        let image = self.inner.render().expect("scene renders");
        image
            .save(kept.join(format!("{name}.png")))
            .expect("audit scene saved");
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::intent::{Command, Intent};
    use crate::jobs::Jobs;
    use crate::path::Path;
    use crate::problem::Problems;
    use crate::view::{Frame, FrameCx, Rest, ShowCx, View};
    use sqyre_domain::ListSort;
    use sqyre_theme::Theme;

    /// What a test view's strip shows: that it is a panel.
    pub(crate) fn test_strip() -> crate::view::StripPicture {
        crate::view::StripPicture::Icon(crate::widgets::icon::ActionIconSpec::PanelRight)
    }

    /// Show `view` at `place`, through the side panels' own call there.
    fn show_at<V: crate::view::SideView>(
        cx: &mut ShowCx<'_>,
        place: crate::intent::Place,
        segment: crate::path::Segment,
        view: &mut V,
    ) {
        use crate::intent::{Place, Room};
        match place {
            Place::Toolbar => cx.place(Room::Toolbar, segment, view),
            Place::Left => cx.bar(segment, view),
            Place::Center => cx.place(Room::Center, segment, view),
            Place::Right => cx.side(segment, view),
            Place::Window => cx.place(Room::Window, segment, view),
        }
    }

    /// How often the shell polled the app and asked it for a frame.
    #[derive(Default)]
    pub(crate) struct Calls {
        pub(crate) polls: usize,
        pub(crate) frames: usize,
    }

    /// The app these tests drive: one view that owns its state, drawn
    /// as the root, with a record of what the shell asked. It derefs
    /// to the view, so a test reads and sets that state on the app.
    pub(crate) struct TestApp<V> {
        view: V,
        on_intent: fn(&mut V, &Intent),
        jobs: Jobs,
        pub(crate) cx: FrameCx,
        pub(crate) theme: Theme,
        pub(crate) calls: Calls,
        /// Every intent applied so far, in order.
        intents: Vec<Intent>,
    }

    impl<V> TestApp<V> {
        pub(crate) fn new(view: V) -> Self {
            let problems = std::sync::Arc::new(parking_lot::Mutex::new(Problems::new()));
            Self {
                view,
                on_intent: |_, _| {},
                jobs: Jobs::new(),
                cx: FrameCx::new(problems),
                theme: Theme::brand(),
                calls: Calls::default(),
                intents: Vec::new(),
            }
        }

        /// Have each applied intent change the view's state.
        fn on_intent(self, on_intent: fn(&mut V, &Intent)) -> Self {
            Self { on_intent, ..self }
        }
    }

    impl<V> std::ops::Deref for TestApp<V> {
        type Target = V;

        fn deref(&self) -> &V {
            &self.view
        }
    }

    impl<V> std::ops::DerefMut for TestApp<V> {
        fn deref_mut(&mut self) -> &mut V {
            &mut self.view
        }
    }

    impl<V: View> View for &mut V {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            V::show(self, cx);
        }
    }

    impl<V: View> App for TestApp<V> {
        type Root<'a>
            = &'a mut V
        where
            V: 'a;

        fn poll(&mut self) {
            self.calls.polls += 1;
        }

        fn frame(&mut self) -> Frame<'_, Self::Root<'_>> {
            self.calls.frames += 1;
            Frame {
                root: &mut self.view,
                cx: &self.cx,
                theme: self.theme,
            }
        }

        fn apply(&mut self, intents: Vec<Intent>) {
            for intent in &intents {
                (self.on_intent)(&mut self.view, intent);
            }
            self.intents.extend(intents);
        }

        fn jobs(&self) -> &Jobs {
            &self.jobs
        }
    }

    struct ButtonRoot {
        clicks: u32,
    }

    impl View for ButtonRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            if cx.icon_button(
                crate::widgets::icon::ActionIconSpec::Glyph(crate::widgets::icon::glyph::PLAY),
                "Press me",
            ) {
                cx.intent(Intent::Run(Path::root(), Command::RunMacro));
            }
            if cx.icon_button(crate::widgets::icon::ActionIconSpec::MouseDrag, "Paint me") {
                cx.intent(Intent::Run(Path::root(), Command::RunMacro));
            }
            if cx.icon_button(
                crate::widgets::icon::ActionIconSpec::Glyph(crate::widgets::icon::glyph::STOP),
                "Stop here",
            ) {
                cx.intent(Intent::Run(Path::root(), Command::RunMacro));
            }
            if cx.icon_button(crate::widgets::icon::ActionIconSpec::Grid, "Grid icon") {
                cx.intent(Intent::Run(Path::root(), Command::RunMacro));
            }
        }
    }

    fn count_run(clicks: &mut u32, intent: &Intent) {
        if matches!(intent, Intent::Run(_, Command::RunMacro)) {
            *clicks += 1;
        }
    }

    fn counter_app() -> TestApp<ButtonRoot> {
        TestApp::new(ButtonRoot { clicks: 0 })
            .on_intent(|root, intent| count_run(&mut root.clicks, intent))
    }

    /// A 1x1 red RGBA PNG, a program's saved icon bytes.
    const ONE_PIXEL_PNG: [u8; 70] = [
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6,
        0, 0, 0, 31, 21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240,
        31, 0, 5, 0, 1, 255, 137, 153, 61, 29, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];

    struct IconRowRoot {
        clicks: u32,
    }

    impl View for IconRowRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let path = Path::root();
            let icon = cx.program_icon(&sqyre_domain::NameKey::of("Game"));
            let game = cx.program_row(&path, "Game", false, icon.as_ref(), None);
            if game.clicked {
                cx.intent(Intent::Run(Path::root(), Command::RunMacro));
            }
            let plain = cx.selectable_row_outcome("Plain", false);
            if plain.clicked {
                cx.intent(Intent::Run(Path::root(), Command::RunMacro));
            }
        }
    }

    fn icon_row_app() -> TestApp<IconRowRoot> {
        let mut app = TestApp::new(IconRowRoot { clicks: 0 })
            .on_intent(|root, intent| count_run(&mut root.clicks, intent));
        let icon = std::sync::Arc::from(&ONE_PIXEL_PNG[..]);
        app.cx.set_library(crate::view::LibraryCx {
            program_icons: [(sqyre_domain::NameKey::of("Game"), icon)].into(),
            ..Default::default()
        });
        app
    }

    struct TreeRoot {
        rows: Vec<crate::widgets::tree::TreeRow>,
    }

    impl View for TreeRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let _ = cx.tree_view(&self.rows, false, &[], &Default::default(), None);
        }
    }

    fn tree_app() -> TestApp<TreeRoot> {
        use sqyre_domain::{kind, EntityId, TreeNodeRef};
        let root = EntityId::<kind::Action>::new();
        let row = |id: EntityId<kind::Action>,
                   label: &str,
                   icon: Option<std::sync::Arc<[u8]>>|
         -> crate::widgets::tree::TreeRow {
            use crate::widgets::tree::{tree_row, TreeNode, TreeRow};
            TreeRow {
                label: label.to_string(),
                program_icon: icon,
                ..tree_row(TreeNode::Action(id), TreeNodeRef::Action(root), 0, false)
            }
        };
        TestApp::new(TreeRoot {
            rows: vec![
                row(root, "Loop", Some(std::sync::Arc::from(&ONE_PIXEL_PNG[..]))),
                row(EntityId::new(), "Wait", None),
            ],
        })
    }

    #[test]
    fn a_tree_row_with_a_program_icon_still_renders_its_label() {
        let mut harness = Harness::new(tree_app());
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

    /// A row's pills stand in for its name, which stays its accessible
    /// name; a pill too long for the row is cut short.
    #[test]
    fn a_tree_row_shows_its_pills_in_place_of_its_name() {
        let mut app = tree_app();
        let long = "wheat ".repeat(200);
        let rows = &mut app.view.rows;
        rows[0].pills = vec!["3".into(), "Barley".into()];
        let mut third = rows[1].clone();
        third.node = crate::widgets::tree::TreeNode::Action(sqyre_domain::EntityId::new());
        third.label = "Type".into();
        third.pills = vec![long.clone(), "after".into()];
        rows.push(third);
        let mut harness = Harness::new(app);
        harness.run();
        assert!(harness.draws_text("3") && harness.draws_text("Barley"));
        assert!(!harness.draws_text("Loop"), "the pills replace the name");
        assert!(harness.has_label("Loop"), "which stays accessible");
        assert!(harness.draws_text("Wait"), "no pills: the name shows");
        assert!(!harness.draws_text("Type"));
        assert!(!harness.draws_text(&long), "the long pill is cut");
        assert!(harness.draws_text_where(|text| text.starts_with("wheat") && text.ends_with('…')));
        assert!(!harness.draws_text("after"), "and ends the row");
    }

    /// Each action's pills are its icon's colour, and a variable's chip
    /// inside one is outlined (`action-tree.md`).
    #[test]
    fn a_tree_rows_pills_are_the_colour_of_its_icon() {
        use crate::shell::to_egui_color;
        use sqyre_domain::ActionCategory;
        let mut app = tree_app();
        let theme = app.theme;
        let palette = theme.palette();
        let pastels = palette.action_pastels;
        let rows = &mut app.view.rows;
        rows[0].category = Some(ActionCategory::ControlFlow);
        rows[0].pills = vec!["3".into(), "{gone}".into()];
        rows[1].category = Some(ActionCategory::Wait);
        rows[1].pills = vec!["250 ms".into()];
        let mut harness = Harness::new(app);
        harness.run();
        let fills = fills(&harness.inner.output().shapes);
        let filled = |color| {
            let color = to_egui_color(color);
            fills.iter().filter(|(_, fill)| *fill == color).count()
        };
        assert_eq!(filled(pastels.control_flow), 3, "a badge and two pills");
        assert_eq!(filled(pastels.wait), 2, "a badge and a pill");
        assert_eq!(filled(palette.accent), 0, "none is the accent");
        let chips = harness.framed(pastels.warning, pastels.control_flow.outline_on());
        assert_eq!(chips.len(), 1, "the chip stands off its pill");
    }

    #[test]
    fn a_program_row_shows_its_name_and_keeps_its_click() {
        let mut harness = Harness::new(icon_row_app());
        harness.run();
        assert!(
            harness.has_label("Game"),
            "the icon row keeps its accessible name"
        );
        assert!(harness.draws_text("Game"), "the name is drawn");
        assert!(harness.has_label("Plain"), "the plain row stands beside it");
        harness.click_label("Game");
        harness.run_steps(2);
        assert_eq!(harness.state().clicks, 1, "the icon row still clicks");
        harness.click_label("Plain");
        harness.run_steps(2);
        assert_eq!(harness.state().clicks, 2, "and so does the row without one");
    }

    struct BareProgramRow;

    impl View for BareProgramRow {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.program_row(&Path::root(), "Quest", false, None, None);
        }
    }

    #[test]
    fn a_program_without_an_icon_is_the_programs_glyph() {
        struct InBar;
        impl View for InBar {
            fn show(&mut self, cx: &mut ShowCx<'_>) {
                cx.bar(crate::path::Segment::Named("list"), &mut BareProgramRow);
            }
        }
        fn check(app: TestApp<impl View + 'static>, named: bool) {
            let mut harness = Harness::new(app);
            harness.run();
            assert!(harness.has_label("Quest"));
            assert_eq!(harness.draws_text("Quest"), named);
            assert!(
                harness.draws_text(crate::glyph::APP_WINDOW),
                "the Programs glyph stands for it"
            );
        }
        check(TestApp::new(BareProgramRow), true);
        check(TestApp::new(InBar), false);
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
                crate::intent::Room::Window,
                crate::path::Segment::Named("deep"),
                &mut Leaf("Deep content"),
            );
        }
    }

    #[test]
    fn window_place_shows_a_window_surface() {
        let mut harness = Harness::new(TestApp::new(WindowRoot));
        harness.run();
        assert!(harness.has_label("Deep content"));
        harness.audit_shot("window-surface");
    }

    struct PaletteRoot {
        query: String,
        selected: usize,
        picked: Option<usize>,
        closed: bool,
        open_now: bool,
    }

    impl View for PaletteRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let rows = vec![
                crate::PaletteRowView {
                    label: "Farm".into(),
                    hint: "Macro".into(),
                    icon: crate::ActionIconSpec::Glyph(crate::glyph::PLAY),
                    saved_icon: None,
                    place: None,
                    icon_only: false,
                },
                crate::PaletteRowView {
                    label: "Fish".into(),
                    hint: "Macro".into(),
                    icon: crate::ActionIconSpec::Glyph(crate::glyph::PLAY),
                    saved_icon: None,
                    place: None,
                    icon_only: false,
                },
                crate::PaletteRowView {
                    label: "Feed".into(),
                    hint: "Macro".into(),
                    icon: crate::ActionIconSpec::Glyph(crate::glyph::PLAY),
                    saved_icon: None,
                    place: None,
                    icon_only: false,
                },
            ];
            let mut sort = ListSort::default();
            let outcome = cx.palette(
                &Path::named("palette"),
                (&mut self.query, &mut sort),
                &rows,
                &mut self.selected,
                self.open_now,
            );
            self.open_now = false;
            match outcome {
                crate::PaletteOutcome::Picked(index) => self.picked = Some(index),
                crate::PaletteOutcome::EscapeClose | crate::PaletteOutcome::Closed => {
                    self.closed = true;
                }
                crate::PaletteOutcome::QueryChanged
                | crate::PaletteOutcome::EscapeClear
                | crate::PaletteOutcome::Moved
                | crate::PaletteOutcome::Open => {}
            }
        }
    }

    fn palette_app() -> TestApp<PaletteRoot> {
        TestApp::new(PaletteRoot {
            query: String::new(),
            selected: 0,
            picked: None,
            closed: false,
            open_now: true,
        })
    }

    /// The palette opens focused on its search, arrows move its
    /// keyboard selection wrapping at both ends, and Enter picks
    /// it (surfaces.md, lists.md).
    #[test]
    fn palette_arrows_move_and_enter_picks() {
        let mut harness = Harness::new(palette_app());
        harness.run_steps(3);
        assert!(harness.has_label("Search commands"), "palette search shows");
        assert!(harness.has_label_contains("Farm"), "rows show");
        harness.audit_shot("palette");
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
        let mut harness = Harness::new(palette_app());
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

    struct IconJumpRoot {
        query: String,
        selected: usize,
        picked: Option<usize>,
        open_now: bool,
    }

    impl View for IconJumpRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let rows = vec![crate::PaletteRowView {
                label: "Game".into(),
                hint: String::new(),
                icon: crate::ActionIconSpec::Glyph(crate::glyph::APP_WINDOW),
                saved_icon: None,
                place: None,
                icon_only: true,
            }];
            let mut sort = ListSort::default();
            let outcome = cx.palette(
                &Path::named("palette"),
                (&mut self.query, &mut sort),
                &rows,
                &mut self.selected,
                self.open_now,
            );
            self.open_now = false;
            if let crate::PaletteOutcome::Picked(index) = outcome {
                self.picked = Some(index);
            }
        }
    }

    /// A palette jump to a program is that program's icon; the name is
    /// the accessible name (`shell.md`).
    #[test]
    fn an_icon_only_palette_jump_is_its_icon() {
        let mut harness = Harness::new(TestApp::new(IconJumpRoot {
            query: String::new(),
            selected: 0,
            picked: None,
            open_now: true,
        }));
        harness.run_steps(3);
        assert!(harness.has_label("Game"), "the jump keeps its name");
        assert!(!harness.draws_text("Game"), "the jump draws no name");
        harness.click_label("Game");
        harness.run_steps(2);
        assert_eq!(harness.state().picked, Some(0), "a click picks the jump");
    }

    struct LabelRoot(&'static str);

    impl View for LabelRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.text(self.0);
        }
    }

    struct WindowOpenRoot {
        open: bool,
    }

    impl View for WindowOpenRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let mut child = LabelRoot("Log content");
            cx.window_surface(&Path::named("logs"), "Logs", &mut self.open, &mut child);
        }
    }

    /// A closable window follows its caller's open state: the
    /// close button (or Esc) writes it false, the window goes.
    #[test]
    fn window_surface_follows_its_open_state() {
        let mut harness = Harness::new(TestApp::new(WindowOpenRoot { open: true }));
        harness.run();
        assert!(harness.has_label("Log content"), "window contents show");
        harness.audit_shot("window-open-surface");
        harness.state_mut().open = false;
        harness.run();
        assert!(
            !harness.has_label("Log content"),
            "closing the state closes the window"
        );
    }

    struct LogImageRoot {
        state: crate::ImageViewState,
        clicked: bool,
    }

    impl View for LogImageRoot {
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
                &mut self.state,
                false,
                &[sqyre_ports::DesktopRect::new(0, 0, 1, 1)],
                None,
            ) {
                self.clicked = true;
            }
        }
    }

    /// A log frame paints its texture under its label, marks and
    /// all, without needing saved image bytes (action-logs.md).
    #[test]
    fn log_image_paints_its_frame() {
        let mut harness = Harness::new(TestApp::new(LogImageRoot {
            state: crate::ImageViewState::default(),
            clicked: false,
        }));
        harness.run();
        assert!(harness.has_label("region"), "the frame is named");
        harness.audit_shot("log-image");
    }

    struct HoverPaintRoot {
        painted: Option<egui::Rect>,
    }

    impl View for HoverPaintRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let image = sqyre_ports::LogImage {
                label: "region".into(),
                width: 720,
                height: 540,
                rgba: std::sync::Arc::new(vec![255; 720 * 540 * 4]),
                annotations: Vec::new(),
            };
            let (
                ui,
                Rest {
                    theme, textures, ..
                },
            ) = cx.split();
            self.painted = Some(crate::widgets::image_view::paint_hover_image(
                ui,
                textures,
                theme,
                &image,
                &[],
                &[],
            ));
        }
    }

    /// Hovering a log thumbnail shows it larger in its tooltip
    /// (action-logs.md): the hover painting fits a 720×540 frame
    /// to the 450×337.5 hover box.
    #[test]
    fn log_hover_image_paints_at_the_hover_box() {
        let mut harness = Harness::new(TestApp::new(HoverPaintRoot { painted: None }));
        harness.run_steps(2);
        let rect = harness.state().painted.expect("the hover image painted");
        assert_eq!(
            [rect.width(), rect.height()],
            [450.0, 337.5],
            "fitted to the hover box, larger than the thumbnail's fit"
        );
    }

    struct PromptRoot {
        behind: String,
        prompt_text: String,
        open: bool,
    }

    impl View for PromptRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.name_edit("Message", "", &mut self.behind, false);
            if self.open {
                let id = cx.ui().make_persistent_id("recorder-prompt");
                crate::surface::Surface::recorder(id).show(cx.ui(), |ui| {
                    crate::widgets::singleline_response(ui, "Prompt keys", &mut self.prompt_text);
                });
            }
        }
    }

    /// The recorder Prompt: shown while its state is open, takes the
    /// typing (the field behind it does not), gone when closed.
    #[test]
    fn prompt_surface_shows_takes_typing_and_closes_with_its_state() {
        let mut harness = Harness::new(TestApp::new(PromptRoot {
            behind: String::new(),
            prompt_text: String::new(),
            open: true,
        }));
        harness.run();
        assert!(
            harness.has_label("Prompt keys"),
            "recorder prompt contents render"
        );
        harness.audit_shot("prompt-surface");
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
                crate::widgets::icon::ActionIconSpec::Glyph(crate::widgets::icon::glyph::TRASH),
                crate::widgets::ButtonKind::Danger,
            );
        }
    }

    /// The confirm prompt renders its message and buttons, and each
    /// button emits its intent for the path it was shown for.
    #[test]
    fn confirm_prompt_emits_confirm_and_close() {
        let mut harness = Harness::new(TestApp::new(ConfirmRoot));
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

        let mut harness = Harness::new(TestApp::new(ConfirmRoot));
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
        let mut harness = Harness::new(TestApp::new(ConfirmRoot));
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
        let mut harness = Harness::new(TestApp::new(ConfirmRoot));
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
        let mut harness = Harness::new(TestApp::new(ConfirmRoot));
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

    struct PopupRoot {
        picked: Option<&'static str>,
    }

    impl View for PopupRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let anchor = crate::widgets::icon_response(
                cx.ui(),
                crate::widgets::icon::glyph::PLUS.into(),
                "Open choices",
            );
            let id = cx.ui().make_persistent_id("choice-menu");
            crate::surface::Surface::menu(id, &anchor).show(cx.ui(), |ui| {
                if crate::widgets::icon_button(
                    ui,
                    &crate::widgets::icon::ActionIconSpec::Glyph(
                        crate::widgets::icon::glyph::CHECK,
                    ),
                    "Choice A",
                ) {
                    self.picked = Some("a");
                    crate::surface::close_popups(ui.ctx());
                }
            });
        }
    }

    #[test]
    fn popup_surface_opens_on_its_anchor_and_a_pick_lands() {
        let mut harness = Harness::new(TestApp::new(PopupRoot { picked: None }));
        harness.run();
        assert!(!harness.has_label("Choice A"), "menu starts closed");
        harness.click_label("Open choices");
        harness.run();
        assert!(
            harness.has_label("Choice A"),
            "the anchor opens the menu surface"
        );
        harness.audit_shot("popup-surface");
        harness.click_label("Choice A");
        harness.run();
        assert_eq!(harness.state().picked, Some("a"));
    }

    /// A long scrolling text in one kind of container.
    #[derive(Clone, Copy, Debug)]
    enum LongIn {
        Place(crate::intent::Place),
        Window,
        Popup,
    }

    /// Keeps the right edge of the container it was last shown in.
    struct LongText {
        clip_right: f32,
    }

    impl crate::view::SideView for LongText {
        fn strip(&self) -> crate::view::StripPicture {
            test_strip()
        }
    }

    impl View for LongText {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            self.clip_right = cx.ui().clip_rect().right();
            cx.scroll_vertical(|cx| (0..80).for_each(|_| cx.text("row")));
        }
    }

    struct LongRoot(LongIn, LongText);

    impl View for LongRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let text = &mut self.1;
            match self.0 {
                LongIn::Place(place) => {
                    show_at(cx, place, crate::path::Segment::Named("long"), text);
                }
                LongIn::Window => {
                    cx.window_surface(&Path::named("long"), "Long", &mut true, text);
                }
                LongIn::Popup => cx.popup_button(
                    &Path::named("long"),
                    crate::widgets::icon::ActionIconSpec::Glyph(crate::widgets::icon::glyph::TAG),
                    "Open long",
                    crate::widgets::ButtonKind::Neutral,
                    &mut true,
                    |cx| (0..80).for_each(|_| cx.text("row")),
                ),
            }
        }
    }

    /// A kind of surface, over the page.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Over {
        Tip,
        /// The tip of a widget that has one already.
        SecondTip,
        Menu,
        Form,
        /// Where the pointer is.
        RowMenu,
        /// Under the row, as by the keyboard.
        RowMenuByKey,
        Prompt,
        Window,
    }

    /// `lines` in a surface of one kind, hanging from a button at `at`.
    struct OverRoot {
        kind: Over,
        at: egui::Rect,
        lines: usize,
    }

    impl View for OverRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            use crate::surface::Surface;
            let lines = self.lines;
            let contents = |ui: &mut egui::Ui| {
                for _ in 0..lines {
                    ui.label("A line that says a thing or two");
                }
            };
            let id = egui::Id::unique("over");
            if self.kind == Over::Window {
                let mut lines = OverLines(lines);
                cx.window_surface(&Path::named("over"), "Over", &mut true, &mut lines);
                return;
            }
            let ui = cx.ui();
            let anchor = ui.interact(self.at, id.with("anchor"), egui::Sense::click());
            let row = egui::PopupAnchor::ParentRect(anchor.rect);
            let shown = match self.kind {
                Over::Tip => Surface::tooltip(&anchor).show(ui, contents),
                Over::SecondTip => {
                    crate::surface::tip(ui, &anchor, "First");
                    Surface::tooltip(&anchor).show(ui, contents)
                }
                Over::Menu => Surface::menu(id, &anchor).show(ui, |ui| {
                    crate::surface::scroll_to_fit(ui, contents);
                }),
                Over::Form => Surface::form(id, &anchor, &mut true).show(ui, contents),
                Over::RowMenu => {
                    let opened = anchor.secondary_clicked();
                    let at = if opened {
                        egui::PopupAnchor::PointerFixed
                    } else {
                        row
                    };
                    Surface::context_menu(id, at, opened).show(ui, contents)
                }
                Over::RowMenuByKey => Surface::context_menu(id, row, true).show(ui, contents),
                Over::Prompt => Surface::prompt(id).show(ui, contents),
                Over::Window => false,
            };
            let _ = shown;
        }
    }

    struct OverLines(usize);

    impl View for OverLines {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.scroll_vertical(|cx| (0..self.0).for_each(|_| cx.text("A line")));
        }
    }

    impl<A: App> Harness<A> {
        /// Where the surfaces over the page stand.
        fn surfaces(&self) -> Vec<egui::Rect> {
            self.inner.ctx.memory(|memory| {
                let layers = memory.layer_ids();
                let over = layers.filter(|layer| {
                    layer.order != egui::Order::Background && memory.areas().is_visible(layer)
                });
                let rects = over.filter_map(|layer| memory.area_rect(layer.id));
                rects.filter(|rect| rect.area() > 0.0).collect()
            })
        }

        /// A press of `button` at `pos` with the pointer.
        fn press_at(&mut self, pos: egui::Pos2, button: egui::PointerButton) {
            self.hold_at(pos, button, 1);
        }

        /// The same, held down for `frames`.
        fn hold_at(&mut self, pos: egui::Pos2, button: egui::PointerButton, frames: usize) {
            let events = &mut self.inner.input_mut().events;
            events.push(egui::Event::PointerMoved(pos));
            self.run_steps(1);
            for pressed in [true, false] {
                let press = egui::Event::PointerButton {
                    pos,
                    button,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                self.inner.input_mut().events.push(press);
                self.run_steps(if pressed { frames } else { 1 });
            }
        }
    }

    /// Whichever surface it is, whatever it holds and wherever it hangs,
    /// it leaves a twentieth of the window clear at each edge
    /// (`surfaces.md`).
    #[test]
    fn every_surface_stays_clear_of_the_windows_edges() {
        for size in [egui::vec2(960.0, 640.0), egui::vec2(420.0, 300.0)] {
            let window = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
            let area = window.shrink2(size * 0.05).expand(0.5);
            let small = egui::vec2(24.0, 16.0);
            let spots = [
                egui::Align2::LEFT_TOP,
                egui::Align2::RIGHT_TOP,
                egui::Align2::LEFT_BOTTOM,
                egui::Align2::RIGHT_BOTTOM,
                egui::Align2::CENTER_CENTER,
            ];
            for kind in [
                Over::Tip,
                Over::SecondTip,
                Over::Menu,
                Over::Form,
                Over::RowMenu,
                Over::RowMenuByKey,
                Over::Prompt,
                Over::Window,
            ] {
                for (spot, lines) in spots.iter().flat_map(|spot| [(spot, 1), (spot, 60)]) {
                    let tall = lines > 1;
                    // No tip of the app's is taller than a window.
                    let lines = match kind {
                        Over::Tip | Over::SecondTip if tall => 6,
                        _ => lines,
                    };
                    let at = spot.align_size_within_rect(small, window);
                    let root = OverRoot { kind, at, lines };
                    let mut harness = Harness::with_size(TestApp::new(root), size.into());
                    harness.run_steps(2);
                    let button = match kind {
                        Over::RowMenu => egui::PointerButton::Secondary,
                        _ => egui::PointerButton::Primary,
                    };
                    let hovers = matches!(kind, Over::Tip | Over::SecondTip);
                    if hovers {
                        let moved = egui::Event::PointerMoved(at.center());
                        harness.inner.input_mut().events.push(moved);
                    } else if matches!(kind, Over::Menu | Over::RowMenu) {
                        harness.press_at(at.center(), button);
                    }
                    harness.run_steps(6);
                    let surfaces = harness.surfaces();
                    let what = format!("{kind:?} of {lines} at {at:?} in {size:?}");
                    let count = if kind == Over::SecondTip { 2 } else { 1 };
                    assert_eq!(surfaces.len(), count, "{what}: {surfaces:?}");
                    for rect in &surfaces {
                        assert!(area.contains_rect(*rect), "{what}: {rect:?}");
                    }
                    if hovers && spot == &egui::Align2::RIGHT_BOTTOM && !tall {
                        harness.audit_shot(&format!("edge-{kind:?}-{}", size.x));
                    }
                }
            }
        }
    }

    /// A window dragged past the edge stops short of it.
    #[test]
    fn a_dragged_window_stays_clear_of_the_edges() {
        let kind = Over::Window;
        let at = egui::Rect::ZERO;
        let mut harness = Harness::new(TestApp::new(OverRoot { kind, at, lines: 1 }));
        harness.run_steps(4);
        let title = harness.surfaces()[0].center_top() + egui::vec2(0.0, 12.0);
        for to in [[950.0, 630.0], [2.0, 2.0]] {
            let from = harness.surfaces()[0].center_top() + egui::vec2(0.0, 12.0);
            harness.drag(false, from.into(), to);
            harness.run_steps(4);
            let rect = harness.surfaces()[0];
            let window = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(960.0, 640.0));
            let area = window.shrink2(window.size() * 0.05).expand(0.5);
            assert!(area.contains_rect(rect), "{rect:?} dragged to {to:?}");
        }
        assert_ne!(
            harness.surfaces()[0].center_top() + egui::vec2(0.0, 12.0),
            title,
            "it was dragged"
        );
    }

    /// Every picker, over the same options.
    struct PickersRoot {
        slot: String,
        framed: String,
        bare: String,
        several: Vec<String>,
        /// What `several` has below its items.
        variables: Vec<crate::RefOption>,
    }

    impl PickersRoot {
        const NAMES: [&'static str; 3] = ["Barn", "Farm", "Field"];

        fn place(wire: &str) -> Option<crate::PlaceRef> {
            crate::PlaceRef::parse(sqyre_domain::ProgramEntityKind::Point, wire)
        }
    }

    impl View for PickersRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            use crate::{widgets, RefOption};
            let options: Vec<RefOption> = Self::NAMES
                .iter()
                .map(|name| {
                    let wire = name.to_lowercase();
                    RefOption::new(*name, wire.clone()).with_place(Self::place(&wire))
                })
                .collect();
            let (ui, mut rest) = cx.split();
            let look = (widgets::icon::glyph::BRACKETS_CURLY, "Slot", "Slot");
            let slot = widgets::picker_slot(ui, &mut rest, look, &self.slot, &options);
            if let Some(wire) = slot {
                self.slot = wire;
            }
            let framed =
                widgets::picker(ui, &mut rest, "Framed", &self.framed, &options, None, 0.0);
            if let Some(wire) = framed {
                self.framed = wire;
            }
            let bare = widgets::picker_frameless(
                ui,
                &mut rest,
                "Bare",
                self.bare.as_str(),
                options.as_slice(),
                None,
                0.0,
            );
            if let Some(wire) = bare {
                self.bare = wire;
            }
            let several = widgets::Several {
                items: &options,
                variables: &self.variables,
            };
            let held = |option: &RefOption| self.several.contains(&option.wire);
            let picked = widgets::grid_picker(ui, &mut rest, "Several", several, None, true, held);
            if let Some(option) = picked {
                self.several.push(option.wire.clone());
            }
        }
    }

    fn pickers() -> Harness<TestApp<PickersRoot>> {
        let mut harness = Harness::new(TestApp::new(PickersRoot {
            slot: String::new(),
            framed: "barn".into(),
            bare: String::new(),
            several: Vec::new(),
            variables: Vec::new(),
        }));
        harness.run_steps(3);
        harness
    }

    /// The variables below a grid's items are searched, sorted and stepped
    /// to with them, each section in its place (`lists.md`).
    #[test]
    fn a_grids_variables_are_searched_sorted_and_reached_by_keyboard() {
        let mut harness = pickers();
        harness.open_picker("Several");
        assert!(!harness.has_label("Variables"), "none are known");
        harness.press_test_key(TestKey::Escape);
        harness.run_steps(2);
        let variables = ["{count}", "{loot}"].map(|wire| crate::RefOption::new(wire, wire));
        harness.state_mut().view.variables = variables.to_vec();
        harness.open_picker("Several");
        assert!(harness.has_label("Variables"));
        let press = |harness: &mut Harness<_>, keys: &[TestKey]| {
            for key in keys {
                harness.press_test_key(*key);
                harness.run_steps(2);
            }
        };
        let (right, down, enter) = (TestKey::ArrowRight, TestKey::ArrowDown, TestKey::Enter);
        press(
            &mut harness,
            &[right, enter, down, enter, down, enter, down, enter],
        );
        let picked = |harness: &mut Harness<TestApp<PickersRoot>>| {
            std::mem::take(&mut harness.state_mut().view.several)
        };
        assert_eq!(picked(&mut harness), ["farm", "{count}", "{loot}", "barn"]);

        // Z to A in each section.
        harness.click_label("Sort Several: Own order");
        harness.run_steps(3);
        harness.click_label("Z to A");
        harness.run_steps(3);
        let top = |harness: &Harness<_>, name: &str| harness.label_rect(name).expect("shown");
        assert!(top(&harness, "Field")[0] < top(&harness, "Barn")[0]);
        let tops = ["Barn", "Variables", "{loot}", "{count}"].map(|name| top(&harness, name)[1]);
        assert!(tops.is_sorted_by(|a, b| a < b), "{tops:?}");

        harness.type_into_label("Search Several", "co");
        harness.run_steps(2);
        assert!(!harness.has_label("Barn") && !harness.has_label("{loot}"));
        press(&mut harness, &[enter]);
        assert_eq!(picked(&mut harness), ["{count}"]);
        harness.type_into_label("Search Several", "zzz");
        harness.run_steps(2);
        assert!(!harness.has_label("Variables"), "nothing under it");
    }

    /// Every picker opens on its search, which has the keyboard, filters
    /// as it is typed in and picks with Enter (`lists.md`).
    #[test]
    fn every_picker_is_searched_and_picked_from_by_keyboard() {
        for picker in ["Slot", "Framed", "Bare", "Several"] {
            let mut harness = pickers();
            harness.click_label(picker);
            harness.run_steps(3);
            let search = format!("Search {picker}");
            assert!(harness.label_is_focused(&search), "{picker}: focused");
            for name in PickersRoot::NAMES {
                assert!(harness.has_label(name), "{picker}: {name}");
            }
            harness.audit_shot(&format!("picker-{picker}"));
            harness.type_into_label(&search, "f");
            harness.run_steps(2);
            assert!(!harness.has_label("Barn"), "{picker}: filtered");
            harness.press_test_key(TestKey::ArrowDown);
            harness.run_steps(2);
            harness.press_test_key(TestKey::Enter);
            harness.run_steps(3);
            let root = harness.state();
            let picked = [&root.slot, &root.framed, &root.bare]
                .into_iter()
                .chain(&root.several);
            // The grid has both on one row, so there is none below.
            let stays = picker == "Several";
            let at = if stays { "farm" } else { "field" };
            assert!(picked.into_iter().any(|wire| wire == at), "{picker}");
            assert_eq!(harness.has_label(&search), stays, "{picker}: closes");
            harness.press_test_key(TestKey::Escape);
            harness.run_steps(2);
            assert!(!harness.has_label(&search), "{picker}: Esc closes it");

            harness.click_label(picker);
            harness.run_steps(3);
            assert!(harness.has_label("Barn"), "{picker}: opens unfiltered");
            harness.type_into_label(&search, "zzz");
            harness.run_steps(2);
            assert!(harness.has_label_contains("No match for"), "{picker}");
        }
    }

    /// With nothing typed Enter picks the value it has, and the arrows
    /// step from there.
    #[test]
    fn a_picker_starts_at_its_value() {
        let mut harness = pickers();
        harness.click_label("Framed");
        harness.run_steps(3);
        harness.press_test_key(TestKey::ArrowDown);
        harness.run_steps(2);
        harness.press_test_key(TestKey::Enter);
        harness.run_steps(2);
        assert_eq!(harness.state().framed, "farm");
    }

    /// A picker of icon-only options is a grid of those icons; the names
    /// stay accessible and are not drawn (`lists.md`).
    struct IconPickersRoot {
        framed: String,
    }

    impl View for IconPickersRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let options: Vec<crate::RefOption> = ["Barn", "Farm", "Field"]
                .into_iter()
                .map(|name| crate::RefOption::new(name, name.to_lowercase()).with_icon_only())
                .collect();
            let (ui, mut rest) = cx.split();
            let picked =
                crate::widgets::picker(ui, &mut rest, "Framed", &self.framed, &options, None, 0.0);
            if let Some(wire) = picked {
                self.framed = wire;
            }
        }
    }

    #[test]
    fn an_icon_picker_is_a_grid_and_draws_no_names() {
        let mut harness = Harness::new(TestApp::new(IconPickersRoot {
            framed: "barn".into(),
        }));
        harness.run_steps(3);
        assert!(harness.has_label("Framed"));
        assert!(!harness.draws_text("Barn"), "the closed button is the icon");
        harness.click_label("Framed");
        harness.run_steps(3);
        for name in ["Barn", "Farm", "Field"] {
            assert!(harness.has_label(name), "{name}");
            assert!(!harness.draws_text(name), "{name} is not drawn");
        }
        harness.click_label("Farm");
        harness.run_steps(3);
        assert_eq!(harness.state().framed, "farm");
        assert!(!harness.has_label("Search Framed"), "a pick closes it");
    }

    /// A field that may be left empty, its options icons alone.
    struct UnsetPickerRoot {
        program: String,
    }

    impl View for UnsetPickerRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            use crate::widgets;
            let options = ["Quest", "Farm"].map(|name| {
                let option = crate::RefOption::new(name, name);
                option.with_icon_only().with_program()
            });
            let (ui, mut rest) = cx.split();
            let offered = widgets::Offered::or_unset(&options[..]);
            let current = self.program.as_str();
            let picked =
                widgets::picker_frameless(ui, &mut rest, "Program", current, offered, None, 0.0);
            if let Some(wire) = picked {
                self.program = wire;
            }
        }
    }

    /// "Not set" stands over the options and empties the field, but what is
    /// typed never finds it beside another option (`fields.md`).
    #[test]
    fn not_set_empties_a_field_and_is_not_found_beside_an_option() {
        let mut harness = Harness::new(TestApp::new(UnsetPickerRoot {
            program: "Quest".into(),
        }));
        harness.run_steps(3);
        assert!(
            !harness.draws_text("Quest"),
            "the closed button is its icon"
        );
        harness.open_picker("Program");
        harness.audit_shot("picker-unset-icons");
        let top = |harness: &Harness<_>, name: &str| harness.label_rect(name).expect("shown")[1];
        assert!(top(&harness, "Not set") < top(&harness, "Farm"));
        // In "Not set" too.
        harness.type_into_label("Search Program", "st");
        harness.run_steps(2);
        assert!(harness.has_label("Quest") && !harness.has_label("Not set"));
        harness.press_test_key(TestKey::Enter);
        harness.run_steps(3);
        assert_eq!(harness.state().program, "Quest");
        harness.open_picker("Program");
        harness.click_label("Not set");
        harness.run_steps(3);
        assert_eq!(harness.state().program, "");
        assert!(harness.draws_text("Not set"));
    }

    struct ProgramPickerRoot {
        framed: String,
    }

    impl View for ProgramPickerRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let options: Vec<crate::RefOption> = ["Quest"]
                .into_iter()
                .map(|name| {
                    crate::RefOption::new(name, name)
                        .with_icon_only()
                        .with_program()
                })
                .collect();
            let (ui, mut rest) = cx.split();
            let picked =
                crate::widgets::picker(ui, &mut rest, "Program", &self.framed, &options, None, 0.0);
            if let Some(wire) = picked {
                self.framed = wire;
            }
        }
    }

    #[test]
    fn a_program_picker_without_an_icon_is_the_programs_glyph() {
        let mut harness = Harness::new(TestApp::new(ProgramPickerRoot {
            framed: "Quest".into(),
        }));
        harness.run_steps(3);
        assert!(
            !harness.draws_text("Quest"),
            "the closed button is the icon"
        );
        assert!(
            harness.draws_text(crate::glyph::APP_WINDOW),
            "the closed button is the Programs glyph"
        );
        harness.click_label("Program");
        harness.run_steps(3);
        assert!(harness.has_label("Quest"));
        assert!(!harness.draws_text("Quest"), "the cell is not the name");
        assert!(
            harness.draws_text(crate::glyph::APP_WINDOW),
            "the cell is the Programs glyph"
        );
    }

    struct SavedIconPickerRoot {
        framed: String,
    }

    impl View for SavedIconPickerRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let icon = std::sync::Arc::from(&ONE_PIXEL_PNG[..]);
            let options = [crate::RefOption::new("Quest", "Quest")
                .with_saved_icon(icon)
                .with_icon_only()
                .with_program()];
            let (ui, mut rest) = cx.split();
            let picked =
                crate::widgets::picker(ui, &mut rest, "Program", &self.framed, &options, None, 0.0);
            if let Some(wire) = picked {
                self.framed = wire;
            }
        }
    }

    #[test]
    fn a_picker_grid_falls_back_to_the_saved_icon() {
        let mut harness = Harness::new(TestApp::new(SavedIconPickerRoot {
            framed: "Quest".into(),
        }));
        harness.run_steps(3);
        harness.click_label("Program");
        harness.run_steps(3);
        assert!(harness.has_label("Quest"));
        assert!(!harness.draws_text("Quest"), "the cell is not the name");
        assert!(
            !harness.draws_text(crate::glyph::APP_WINDOW),
            "the cell is the saved icon, not the Programs glyph"
        );
    }

    /// The sort menu stands over the picker's popup, and what it picks
    /// lasts (`lists.md`).
    #[test]
    fn a_picker_sorts_and_its_keys_follow() {
        for picker in ["Slot", "Framed", "Bare"] {
            let mut harness = pickers();
            harness.state_mut().framed = String::new();
            harness.click_label(picker);
            harness.run_steps(3);
            let (search, own) = (
                format!("Search {picker}"),
                format!("Sort {picker}: Own order"),
            );
            harness.click_label(&own);
            harness.run_steps(3);
            assert!(harness.has_label("Z to A"), "{picker}: the menu");
            harness.audit_shot(&format!("picker-sort-{picker}"));
            harness.press_test_key(TestKey::Escape);
            harness.run_steps(3);
            assert!(!harness.has_label("Z to A"), "{picker}: Esc closes it");
            assert!(harness.label_is_focused(&search), "{picker}: alone");
            harness.click_label(&own);
            harness.run_steps(3);
            harness.click_label("Z to A");
            harness.run_steps(3);
            assert!(!harness.has_label("A to Z"), "{picker}: a pick closes it");
            assert!(harness.label_is_focused(&search), "{picker}: alone");
            let top = |harness: &Harness<TestApp<PickersRoot>>, name| {
                harness.label_rects(name).last().expect("a row")[1]
            };
            assert!(top(&harness, "Field") < top(&harness, "Farm"), "{picker}");
            assert!(top(&harness, "Farm") < top(&harness, "Barn"), "{picker}");
            harness.press_test_key(TestKey::ArrowDown);
            harness.run_steps(2);
            harness.press_test_key(TestKey::Enter);
            harness.run_steps(3);
            let root = harness.state();
            let picked = [&root.slot, &root.framed, &root.bare];
            assert!(picked.into_iter().any(|wire| wire == "farm"), "{picker}");
            harness.click_label(picker);
            harness.run_steps(3);
            let sorted = format!("Sort {picker}: Z to A");
            assert!(harness.has_label(&sorted), "{picker}: it lasts");
            harness.click_at([900.0, 600.0]);
            harness.run_steps(3);
            assert!(!harness.has_label(&search), "{picker}: a click closes it");
        }
    }

    #[test]
    fn action_types_sort_inside_their_categories() {
        use sqyre_domain::{action_type_table, ActionCategory};
        let mut harness = action_types([900.0, 1200.0]);
        harness.click_label("Sort action types: Own order");
        harness.run_steps(3);
        harness.click_label("Z to A");
        harness.run_steps(3);
        let at = |label: &str| {
            let rects = harness.label_rects(label);
            let rect = rects.last().unwrap_or_else(|| panic!("{label} shows"));
            (rect[1].round() as i32, rect[0].round() as i32)
        };
        let mut above = i32::MIN;
        for category in ActionCategory::ALL {
            let types = action_type_table().iter();
            let types = types.filter(|meta| meta.category == *category);
            let mut labels: Vec<_> = types.map(|meta| meta.label).collect();
            labels.sort_by_key(|label| std::cmp::Reverse(label.to_lowercase()));
            let places: Vec<_> = labels.iter().map(|label| at(label)).collect();
            assert!(places.is_sorted(), "{labels:?} at {places:?}");
            assert!(places[0].0 > above, "{category:?} keeps its place");
            above = places[places.len() - 1].0;
        }
        // Side by side they are a grid, which has no rows (`layout.md`).
        assert_eq!(harness.on_stripes(&["Press", "Scroll", "Type"]), [false; 3]);
    }

    /// The popup that adds an action, open until a type is picked.
    struct ActionTypesRoot {
        open: bool,
        picked: Option<sqyre_domain::ActionType>,
    }

    impl View for ActionTypesRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let picked = &mut self.picked;
            cx.popup_button(
                &Path::named("types"),
                crate::widgets::icon::ActionIconSpec::Glyph(crate::widgets::icon::glyph::PLUS),
                "Add",
                crate::widgets::ButtonKind::Create,
                &mut self.open,
                |cx| *picked = cx.action_type_picker().or(*picked),
            );
            self.open &= picked.is_none();
        }
    }

    fn action_types(size: [f32; 2]) -> Harness<TestApp<ActionTypesRoot>> {
        let root = ActionTypesRoot {
            open: true,
            picked: None,
        };
        let mut harness = Harness::with_size(TestApp::new(root), size);
        harness.run_steps(4);
        harness
    }

    /// Each category heads a section, in their order, and every action type
    /// stands once, in its own (`action-tree.md`). They stay in columns
    /// inside the popup however small the window.
    #[test]
    fn action_types_stand_once_each_under_their_category() {
        use sqyre_domain::{action_type_table, ActionCategory};
        for size in [[960.0, 1200.0], [360.0, 320.0]] {
            let harness = action_types(size);
            // The section of Wait and its action type share their name.
            let mut heads = Vec::new();
            for category in ActionCategory::ALL {
                let rects = harness.label_rects(category.label()).into_iter();
                let first = rects.min_by(|a, b| a[1].total_cmp(&b[1]));
                heads.push(first.expect("a heading")[1]);
            }
            assert!(heads.is_sorted(), "in order: {heads:?}");
            let popup = harness.surfaces()[0];
            let mut lefts = std::collections::BTreeSet::new();
            for meta in action_type_table() {
                let role = egui::accesskit::Role::Button;
                let nodes = harness.inner.query_all_by_role_and_label(role, meta.label);
                let rects: Vec<egui::Rect> = nodes.map(|node| node.rect()).collect();
                let [rect] = rects[..] else {
                    panic!("{} stands once: {rects:?}", meta.label);
                };
                let place = ActionCategory::ALL.iter().position(|c| *c == meta.category);
                let place = place.expect("a category");
                assert!(rect.top() > heads[place], "{} is in it", meta.label);
                if let Some(next) = heads.get(place + 1) {
                    assert!(rect.bottom() < *next, "{} is in it", meta.label);
                }
                let across = popup.x_range();
                assert!(across.contains(rect.left()) && across.contains(rect.right()));
                lefts.insert(rect.left().round() as i32);
            }
            assert!(lefts.len() <= 2, "in columns: {lefts:?}");
        }
    }

    /// Only the sections that hold a match show, and Enter picks the first.
    #[test]
    fn a_search_of_the_action_types_hides_the_sections_with_no_match() {
        let mut harness = action_types([960.0, 1200.0]);
        let search = "Search action types";
        assert!(harness.label_is_focused(search));
        harness.audit_shot("action-types");
        harness.type_into_label(search, "loo");
        harness.run_steps(3);
        assert!(harness.has_label("Control flow") && harness.has_label("Loop"));
        for gone in ["Mouse & Keyboard", "Detection", "Variables", "Wait", "If"] {
            assert!(!harness.has_label(gone), "{gone}");
        }
        harness.audit_shot("action-types-searched");
        harness.press_test_key(TestKey::Enter);
        harness.run_steps(3);
        let picked = harness.state().picked;
        assert_eq!(picked, Some(sqyre_domain::ActionType::Loop));
        assert!(!harness.has_label(search), "the pick closed it");

        let mut harness = action_types([360.0, 320.0]);
        harness.audit_shot("action-types-small");
        harness.type_into_label(search, "zzz");
        harness.run_steps(3);
        assert!(harness.has_label_contains("No match for"));
        harness.press_test_key(TestKey::Escape);
        harness.run_steps(3);
        assert!(!harness.has_label(search), "Esc closes it");
        assert_eq!(harness.state().picked, None);
    }

    /// The arrows go from section to section in their column, whatever is
    /// typed keeping the keyboard, and Enter picks what they reached.
    #[test]
    fn the_arrows_cross_the_sections_of_the_action_types() {
        use sqyre_domain::ActionType::{FindPixel, ImageSearch, Move, NavigateSelect, Ocr};
        use TestKey::{ArrowDown, ArrowRight, ArrowUp};
        // Mouse & Keyboard has two and a half rows of two, Detection one
        // and a half.
        let cases: [(&[TestKey], _); 5] = [
            (&[], Move),
            (&[ArrowDown, ArrowDown, ArrowDown], ImageSearch),
            (&[ArrowRight, ArrowDown, ArrowDown], Ocr),
            (
                &[ArrowDown, ArrowDown, ArrowDown, ArrowRight, ArrowRight],
                FindPixel,
            ),
            (&[ArrowUp], NavigateSelect),
        ];
        for (keys, reached) in cases {
            let mut harness = action_types([960.0, 640.0]);
            for key in keys {
                harness.press_test_key(*key);
                harness.run_steps(2);
            }
            harness.press_test_key(TestKey::Enter);
            harness.run_steps(2);
            assert_eq!(harness.state().picked, Some(reached));
        }
    }

    /// A field with fixed choices has the same picker, by their labels.
    #[test]
    fn a_fields_choices_are_searched_too() {
        let mut harness = Harness::new(form_app(sqyre_domain::MacroMeta::default()));
        harness.run_steps(2);
        harness.click_nth_label("Hotkey trigger", 1);
        harness.run_steps(3);
        assert!(harness.label_is_focused("Search Hotkey trigger"));
        harness.type_into_label("Search Hotkey trigger", "rel");
        harness.run_steps(2);
        harness.press_test_key(TestKey::Enter);
        harness.run_steps(2);
        let trigger = harness.state().value.hotkey_trigger;
        assert_eq!(trigger, sqyre_domain::HotkeyTrigger::Release);
    }

    #[test]
    fn a_picker_tells_the_option_under_the_pointer() {
        for picker in ["Slot", "Framed", "Bare"] {
            let mut harness = pickers();
            harness.click_label(picker);
            harness.run_steps(3);
            harness.hover_label("Field");
            harness.run_steps(2);
            let place = PickersRoot::place("field").expect("a place");
            let told = harness.state().intents.last();
            assert_eq!(told, Some(&Intent::Preview(place)), "{picker}");
        }
    }

    /// A search whose list holds `names`.
    struct NamesRoot {
        names: Vec<String>,
        query: String,
    }

    impl View for NamesRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let mut sort = ListSort::default();
            let names = crate::RefOption::named(&self.names);
            cx.search_row("things", &names, None, &mut self.query, &mut sort, None);
        }
    }

    /// What is typed in a list's search is completed from the list's names,
    /// until it is one of them (`lists.md`).
    #[test]
    fn a_search_suggests_the_lists_names() {
        let names = ["Barn", "Farm", "Field"].map(String::from).to_vec();
        let query = String::new();
        let mut harness = Harness::new(TestApp::new(NamesRoot { names, query }));
        harness.run_steps(2);
        harness.focus_label("Search things");
        assert!(!harness.has_label("Farm"), "nothing typed");
        harness.type_into_label("Search things", "f");
        harness.run_steps(3);
        assert!(harness.has_label("Farm") && harness.has_label("Field"));
        assert!(!harness.has_label("Barn"));
        harness.audit_shot("search-suggestions");
        harness.press_test_key(TestKey::ArrowDown);
        harness.run_steps(2);
        harness.press_test_key(TestKey::Enter);
        harness.run_steps(3);
        assert_eq!(harness.state().query, "Field");
        assert!(harness.state().intents.len() >= 2, "it reports the pick");
        assert!(!harness.has_label("Farm"), "it is a whole name now");
        assert!(harness.label_is_focused("Search things"));

        harness.state_mut().query = "f".into();
        harness.run_steps(3);
        harness.click_label("Farm");
        harness.run_steps(3);
        assert_eq!(harness.state().query, "Farm");
        harness.state_mut().query = "f".into();
        harness.run_steps(2);
        harness.press_test_key(TestKey::Escape);
        harness.run_steps(3);
        assert_eq!(harness.state().query, "", "Esc clears, as ever");
    }

    /// The suggestions stay through a press on one, however many frames it
    /// lasts (`lists.md`).
    #[test]
    fn a_suggestion_held_down_is_picked_when_let_go() {
        let names = ["Barn", "Farm", "Field"].map(String::from).to_vec();
        let query = String::new();
        let mut harness = Harness::new(TestApp::new(NamesRoot { names, query }));
        harness.run_steps(2);
        harness.focus_label("Search things");
        harness.type_into_label("Search things", "f");
        harness.run_steps(3);
        let [left, top, right, bottom] = harness.label_rects("Farm")[0];
        let pos = egui::pos2(f32::midpoint(left, right), f32::midpoint(top, bottom));
        harness.hold_at(pos, egui::PointerButton::Primary, 3);
        harness.run_steps(2);
        assert_eq!(harness.state().query, "Farm");
        assert!(!harness.has_label("Farm"), "the suggestions go");
    }

    /// A click on the suggestions that picks none, as on their scrollbar,
    /// leaves the box the keyboard, so nothing half typed is taken as
    /// finished (`lists.md`).
    #[test]
    fn a_click_beside_the_suggestions_keeps_the_keyboard_in_the_box() {
        let names = (0..20).map(|n| format!("Farm {n}")).collect();
        let query = String::new();
        let mut harness = Harness::new(TestApp::new(NamesRoot { names, query }));
        harness.run_steps(2);
        harness.focus_label("Search things");
        harness.type_into_label("Search things", "f");
        harness.run_steps(3);
        let bars = harness
            .inner
            .query_all_by_role(egui::accesskit::Role::ScrollBar);
        let bar = bars.last().expect("the suggestions scroll").rect();
        harness.click_at(bar.center().into());
        harness.run_steps(3);
        assert!(harness.label_is_focused("Search things"));
        assert!(harness.has_label_contains("Farm 1"), "they still show");
        assert_eq!(harness.state().query, "f");
    }

    /// Where a [`BoxRoot`]'s text box stands.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum BoxIn {
        /// Low in a page that scrolls.
        Page,
        /// Filling the room.
        Rest,
        Popup,
        Window,
        /// Of one line, as in a form.
        Field,
    }

    struct BoxRoot {
        stands: BoxIn,
        text: String,
    }

    impl BoxRoot {
        fn harness(stands: BoxIn, line_wrap: bool, text: &str) -> Harness<TestApp<Self>> {
            let text = text.to_string();
            let mut app = TestApp::new(Self { stands, text });
            app.theme = Theme::brand().with_line_wrap(line_wrap);
            let names = ["score", "speed", "spare"].map(String::from).to_vec();
            app.cx.set_variable_names(names, Vec::new());
            let mut harness = Harness::new(app);
            harness.run_steps(8);
            harness
        }
    }

    impl View for BoxRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let path = Path::named("box");
            match self.stands {
                BoxIn::Page => cx.scroll_vertical(|cx| {
                    (0..18).for_each(|_| cx.text("row"));
                    cx.multiline_at_completion("Notes", &mut self.text, 3);
                    (0..40).for_each(|_| cx.text("row"));
                }),
                BoxIn::Rest => {
                    cx.yaml_edit("Notes", &mut self.text);
                }
                BoxIn::Popup => cx.popup_button(
                    &path,
                    crate::widgets::icon::ActionIconSpec::Glyph(crate::widgets::icon::glyph::TAG),
                    "Open box",
                    crate::widgets::ButtonKind::Neutral,
                    &mut true,
                    |cx| {
                        cx.multiline_edit("Notes", &mut self.text, 3);
                    },
                ),
                BoxIn::Window => {
                    let mut inside = WindowBox(&mut self.text);
                    cx.window_surface(&path, "Box", &mut true, &mut inside);
                }
                BoxIn::Field => {
                    let names = cx.variable_names();
                    let theme = cx.theme();
                    let variables = crate::widgets::Variables {
                        names: &names,
                        theme,
                    };
                    crate::widgets::singleline_bounded_frameless_with_var_completion(
                        cx.ui(),
                        "Notes",
                        &mut self.text,
                        0.0,
                        variables,
                    );
                }
            }
        }
    }

    struct WindowBox<'a>(&'a mut String);

    impl View for WindowBox<'_> {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.multiline_edit("Notes", self.0, 3);
        }
    }

    impl<A: App> Harness<A> {
        /// Where the text cursor is.
        fn text_cursor(&self) -> egui::Rect {
            let ime = self.inner.output().platform_output.ime;
            ime.expect("a text is typed in").cursor_rect
        }
    }

    /// In a box of several lines the suggestions stand at the text cursor,
    /// only for typing, and their keys are not the text's (`fields.md`).
    #[test]
    fn suggestions_stand_at_the_text_cursor_of_a_box_of_several_lines() {
        let mut harness = BoxRoot::harness(BoxIn::Page, true, "");
        let text = |harness: &Harness<TestApp<BoxRoot>>| harness.state().text.clone();
        harness.type_into_text_box("Notes", "one\ntwo @s");
        harness.run_steps(4);
        let (menu, cursor) = (
            harness.surface_rect(egui::Order::Foreground),
            harness.text_cursor(),
        );
        assert!((menu.top() - cursor.bottom()).abs() < 3.0, "{menu:?}");
        assert!((menu.left() - cursor.left()).abs() < 3.0, "{cursor:?}");
        harness.press_test_key(TestKey::ArrowUp);
        harness.run_steps(2);
        harness.press_test_key(TestKey::Enter);
        harness.run_steps(3);
        assert_eq!(text(&harness), "one\ntwo @spare", "up wraps to the last");
        assert!(!harness.has_label("score"));

        harness.type_text(" @s");
        harness.run_steps(3);
        assert!(harness.has_label("score"));
        harness.press_test_key(TestKey::Escape);
        harness.run_steps(3);
        assert!(!harness.has_label("score"), "Esc closes them");
        harness.press_test_key(TestKey::ArrowLeft);
        harness.run_steps(1);
        harness.press_test_key(TestKey::ArrowRight);
        harness.run_steps(3);
        assert!(!harness.has_label("score"), "nothing for moving there");
        harness.type_text("c");
        harness.run_steps(3);
        assert!(harness.has_label("score"), "Esc left the keyboard there");
        harness.press_test_key(TestKey::Tab);
        harness.run_steps(3);
        assert_eq!(text(&harness), "one\ntwo @spare @score");

        harness.type_text(" @sp");
        harness.run_steps(3);
        harness.click_label("speed");
        harness.run_steps(3);
        harness.type_text("!");
        harness.run_steps(3);
        assert_eq!(text(&harness), "one\ntwo @spare @score @speed!");
        harness.press_test_key(TestKey::Enter);
        harness.run_steps(2);
        assert!(text(&harness).ends_with("!\n"), "Enter is the text's again");
    }

    /// `@` and `{` complete at the text cursor, whatever follows it, and
    /// typing goes on after the pick (`fields.md`).
    #[test]
    fn names_complete_in_the_middle_of_a_text() {
        for (stands, sign, rest, picked) in [
            (BoxIn::Field, "{", " + 1", "{speed}! + 1"),
            (BoxIn::Page, "@", " a\nb", "@speed! a\nb"),
        ] {
            let mut harness = BoxRoot::harness(stands, true, "");
            harness.type_into_text_box("Notes", rest);
            harness.run_steps(2);
            for _ in rest.chars() {
                harness.press_test_key(TestKey::ArrowLeft);
                harness.run_steps(1);
            }
            harness.type_text(&format!("{sign}s"));
            harness.run_steps(3);
            assert!(harness.has_label("score"), "{stands:?} offers them");
            for key in [
                TestKey::ArrowUp,
                TestKey::ArrowDown,
                TestKey::ArrowDown,
                TestKey::Enter,
            ] {
                assert!(harness.has_label("speed"), "{stands:?} until {key:?}");
                harness.press_test_key(key);
                harness.run_steps(3);
            }
            harness.type_text("!");
            harness.run_steps(3);
            assert_eq!(harness.state().text, picked, "{stands:?}");
            assert!(!harness.has_label("speed"), "{stands:?}: it is picked");
        }

        let mut harness = BoxRoot::harness(BoxIn::Field, true, "");
        harness.type_into_text_box("Notes", "{sc}");
        harness.run_steps(2);
        assert!(!harness.has_label("score"), "it is closed");
        harness.press_test_key(TestKey::ArrowLeft);
        harness.run_steps(3);
        harness.click_label("score");
        harness.run_steps(3);
        assert_eq!(harness.state().text, "{score}", "one brace closes it");
        harness.type_text("!");
        harness.run_steps(2);
        assert_eq!(harness.state().text, "{score}!", "typing goes on");
    }

    /// With line wrapping off a box scrolls sideways when a line does not
    /// fit it, to where is typed, and what holds the box scrolls to that
    /// too (`layout.md`).
    #[test]
    fn a_box_scrolls_sideways_to_what_is_typed() {
        for stands in [BoxIn::Page, BoxIn::Rest] {
            let mut harness = BoxRoot::harness(stands, false, "short");
            assert!(harness.sideways_scrollbar_rects().is_empty(), "{stands:?}");
            harness.type_into_text_box("Notes", &format!("{}\n", "line\n".repeat(60)));
            harness.run_steps(60);
            let cursor = harness.text_cursor();
            assert!(harness.window().contains_rect(cursor), "{cursor:?}");
            for _ in 0..30 {
                harness.type_text("longer ");
                harness.run_steps(1);
            }
            harness.run_steps(60);
            let cursor = harness.text_cursor();
            assert!(harness.window().contains_rect(cursor), "{cursor:?}");
            let bars = harness.sideways_scrollbar_rects();
            assert_eq!(bars.len(), 1, "{stands:?}, not the page: {bars:?}");
        }
        let long = "long ".repeat(200);
        for stands in [BoxIn::Page, BoxIn::Rest] {
            // Its scrollbar is in view though its last line is not.
            let tall = format!("{long}\n").repeat(80);
            let harness = BoxRoot::harness(stands, false, &tall);
            let bars = harness.sideways_scrollbar_rects();
            let [[_, _, _, bottom]] = bars[..] else {
                panic!("{stands:?}: {bars:?}");
            };
            assert!(bottom <= harness.window().bottom(), "{stands:?}: {bars:?}");
            let harness = BoxRoot::harness(stands, true, &long);
            assert!(harness.sideways_scrollbar_rects().is_empty(), "{stands:?}");
        }
    }

    /// A box in a surface as wide as what it holds stays the size it is
    /// (`layout.md`).
    #[test]
    fn a_box_of_several_lines_settles_in_a_popup_and_a_window() {
        for stands in [BoxIn::Popup, BoxIn::Window] {
            for line_wrap in [true, false] {
                for text in ["", &"long ".repeat(200)] {
                    let mut harness = BoxRoot::harness(stands, line_wrap, text);
                    harness.run();
                    let early = harness.text_box_rect("Notes");
                    harness.run_steps(60);
                    assert_eq!(harness.text_box_rect("Notes"), early, "{stands:?}");
                    let order = match stands {
                        BoxIn::Window => egui::Order::Middle,
                        _ => egui::Order::Foreground,
                    };
                    let surface = harness.surface_rect(order);
                    assert!(harness.window().contains_rect(surface), "{surface:?}");
                }
            }
        }
    }

    /// Every scrollbar stands on its container's edge, with the
    /// container's padding between it and the content (`layout.md`).
    #[test]
    fn a_scrollbar_stands_on_its_containers_edge() {
        use crate::intent::Place;
        for long in [
            LongIn::Place(Place::Left),
            LongIn::Place(Place::Center),
            LongIn::Place(Place::Right),
            LongIn::Window,
            LongIn::Popup,
        ] {
            let mut harness =
                Harness::new(TestApp::new(LongRoot(long, LongText { clip_right: 0.0 })));
            harness.run_steps(8);
            let bar = harness
                .inner
                .query_all_by_role(egui::accesskit::Role::ScrollBar)
                .next()
                .unwrap_or_else(|| panic!("{long:?} scrolls"))
                .rect();
            let edge = match long {
                LongIn::Place(_) => harness.state().1.clip_right,
                LongIn::Window => harness.surface_rect(egui::Order::Middle).right(),
                LongIn::Popup => harness.surface_rect(egui::Order::Foreground).right(),
            };
            // At most the container's own border between them.
            let gap = edge - bar.right();
            assert!((0.0..=1.5).contains(&gap), "{long:?}: {gap} from the edge");
        }
    }

    struct WideFootRoot {
        clip_bottom: f32,
    }

    impl View for WideFootRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.place(
                crate::intent::Room::Center,
                crate::path::Segment::Named("wide-foot"),
                &mut WideFootBody {
                    clip_bottom: &mut self.clip_bottom,
                },
            );
        }
    }

    struct WideFootBody<'a> {
        clip_bottom: &'a mut f32,
    }

    impl View for WideFootBody<'_> {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            *self.clip_bottom = cx.ui().clip_rect().bottom();
            cx.panel_foot(crate::path::Segment::Field("foot"), |cx| {
                cx.horizontal_scrolled(|cx| {
                    cx.ui().allocate_space(egui::vec2(2000.0, 20.0));
                });
            });
            cx.scroll_vertical(|cx| {
                cx.ui().allocate_space(egui::vec2(10.0, 10.0));
            });
        }
    }

    /// A horizontal scrollbar at a panel's bottom stands on the window's
    /// bottom edge (`layout.md`).
    #[test]
    fn a_horizontal_scrollbar_stands_on_the_windows_bottom() {
        let mut harness = Harness::with_size(
            TestApp::new(WideFootRoot { clip_bottom: 0.0 }),
            [400.0, 300.0],
        );
        harness.run_steps(8);
        let bar = harness
            .sideways_scrollbar_rects()
            .into_iter()
            .next()
            .expect("the foot scrolls sideways");
        let gap = harness.state().clip_bottom - bar[3];
        assert!(
            (0.0..=1.5).contains(&gap),
            "{gap} from the bottom: {bar:?} clip {}",
            harness.state().clip_bottom
        );
    }

    struct SectionPopupRoot {
        meta: sqyre_domain::MacroMeta,
        section: &'static str,
        open: bool,
    }

    impl View for SectionPopupRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let (meta, section) = (&mut self.meta, self.section);
            cx.popup_button(
                &Path::named("section-popup"),
                crate::widgets::icon::ActionIconSpec::Glyph(crate::widgets::icon::glyph::TAG),
                "Open tags",
                crate::widgets::ButtonKind::Neutral,
                &mut self.open,
                |cx| cx.form_section(meta, section),
            );
        }
    }

    /// A popup holding a section keeps one width whatever is typed in it,
    /// its entry box filling it (`layout.md`).
    #[test]
    fn a_popup_keeps_its_width_whatever_its_fields_hold() {
        let mut harness = Harness::new(TestApp::new(SectionPopupRoot {
            meta: sqyre_domain::MacroMeta::default(),
            section: "Grouping",
            open: true,
        }));
        // The popup's width, and its entry box's.
        let widths = |harness: &Harness<TestApp<SectionPopupRoot>>| {
            let popup = harness.surface_rect(egui::Order::Foreground);
            let entry = harness.rect_of(egui::Role::TextInput, "Tags");
            (popup.width(), entry.width())
        };
        harness.run_steps(4);
        let empty = widths(&harness);
        // The field's icon and separator, and the frames' padding.
        assert!(empty.0 - empty.1 < 80.0, "slack around the box: {empty:?}");

        harness.type_into_text_box("Tags", "Game Inventory Slots");
        harness.run_steps(20);
        harness.audit_shot("section-popup");
        assert_eq!(widths(&harness), empty, "typed");
        harness.press_test_key(TestKey::Enter);
        harness.run_steps(4);
        assert!(harness.has_label("Remove Game Inventory Slots"));
        assert_eq!(widths(&harness), empty, "added");
    }

    /// A popup's fields stand one below the other, as wide as each other,
    /// and stay so frame after frame (`layout.md`).
    #[test]
    fn a_popups_fields_fill_its_width() {
        let mut harness = Harness::new(TestApp::new(SectionPopupRoot {
            meta: sqyre_domain::MacroMeta::default(),
            section: "Delays",
            open: true,
        }));
        let pairs = |harness: &Harness<_>| {
            ["Global delay", "Keyboard delay", "Mouse delay"]
                .map(|label| harness.field_pair_frame(label).expect(label))
        };
        harness.run_steps(4);
        let first = pairs(&harness);
        for two in first.windows(2) {
            assert_eq!(two[0].x_range(), two[1].x_range(), "{first:?}");
            assert!(two[0].bottom() < two[1].top(), "{first:?}");
        }
        let popup = harness.surface_rect(egui::Order::Foreground);
        let sides = [
            first[0].left() - popup.left(),
            popup.right() - first[0].right(),
        ];
        assert!(
            (sides[0] - sides[1]).abs() < 1.5,
            "in the middle: {sides:?}"
        );
        harness.run_steps(20);
        assert_eq!(pairs(&harness), first);
        harness.audit_shot("section-popup-fields");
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

    struct PillRoot;

    impl View for PillRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let theme = *cx.theme();
            crate::widgets::pill::Pill::new("Sample pill", sqyre_theme::BRAND_GOLD)
                .show(cx.ui(), &theme);
        }
    }

    #[test]
    fn pill_renders_its_text_at_a_measured_size() {
        let mut harness = Harness::new(TestApp::new(PillRoot));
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
        harness.audit_shot("pill");
    }

    struct SpinnerRoot;

    impl View for SpinnerRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.loading("Loading windows");
        }
    }

    /// The brand spinner: a ProgressIndicator beside its message,
    /// and while it shows it keeps scheduling repaints at its pace
    /// (a settled frame would leave the delay at `MAX`).
    #[test]
    fn spinner_shows_and_keeps_repainting() {
        let mut harness = Harness::new(TestApp::new(SpinnerRoot));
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
        harness.audit_shot("spinner");
    }

    /// A form over one saved value (the walk's `cx.form`).
    struct FormRoot<T> {
        value: T,
    }

    impl<T: sqyre_domain::Visit> View for FormRoot<T> {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.form(&mut self.value);
        }
    }

    /// A form of any saved value.
    struct AnyForm(Box<dyn sqyre_domain::Visit>);

    impl View for AnyForm {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.form(&mut *self.0);
        }
    }

    fn form_app<T: sqyre_domain::Visit>(value: T) -> TestApp<FormRoot<T>> {
        TestApp::new(FormRoot { value })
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
        harness.open_advanced();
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
            let mut harness = Harness::new(form_app(blank));
            harness.run_steps(2);
            assert_form_labels(&mut harness, &expected, &format!("{ty:?}"));
            if *ty == ActionType::ImageSearch {
                harness.audit_shot("form-image-search");
            }
        }
    }

    /// An action that has a name shows it above Disabled, the Else
    /// toggle and its own fields, and shows it once (`layout.md`).
    #[test]
    fn an_actions_name_is_the_first_field_of_its_form() {
        use sqyre_domain::{Action, ActionType};

        struct ActionForm(Action);
        impl View for ActionForm {
            fn show(&mut self, cx: &mut ShowCx<'_>) {
                cx.action_form(&mut self.0);
            }
        }

        let mut named = Vec::new();
        for ty in ActionType::ALL {
            let action = Action::blank(*ty);
            let has_name = visible_label_counts(&action.kind).contains_key("Name");
            let has_else = action.has_else();
            let mut harness = Harness::new(TestApp::new(ActionForm(action)));
            harness.run_steps(2);
            let names = harness.field_pair_frames("Name");
            assert_eq!(names.len(), usize::from(has_name), "{ty:?}: {names:?}");
            let Some(name) = names.first() else {
                continue;
            };
            named.push(*ty);
            for other in harness.pair_frames() {
                assert!(
                    other == *name || name.bottom() <= other.top(),
                    "{ty:?}: {other:?} is not under the name {name:?}"
                );
            }
            let disabled = harness
                .field_pair_frame("Disabled")
                .expect("a Disabled field");
            assert_eq!(name.left(), disabled.left(), "{ty:?}");
            let add_else = harness.field_pair_frame("Add else");
            assert_eq!(add_else.is_some(), has_else, "{ty:?}");
        }
        assert_eq!(named.len(), 8, "the actions that have a name: {named:?}");
    }

    /// One value that has a form.
    pub(crate) enum AForm {
        Macro(sqyre_domain::MacroMeta),
        Point(sqyre_domain::Point),
        SearchArea(sqyre_domain::SearchArea),
        Item(sqyre_domain::Item),
        Mask(sqyre_domain::Mask),
        OverlayButton(sqyre_domain::OverlayButton),
        Action(sqyre_domain::ActionKind),
    }

    impl AForm {
        /// The value, to show its form.
        pub(crate) fn boxed(self) -> Box<dyn sqyre_domain::Visit> {
            match self {
                Self::Macro(value) => Box::new(value),
                Self::Point(value) => Box::new(value),
                Self::SearchArea(value) => Box::new(value),
                Self::Item(value) => Box::new(value),
                Self::Mask(value) => Box::new(value),
                Self::OverlayButton(value) => Box::new(value),
                Self::Action(value) => Box::new(value),
            }
        }
    }

    /// A blank form of every kind, by name.
    pub(crate) fn every_form() -> Vec<(String, AForm)> {
        use sqyre_domain::{ActionKind, ActionType};

        let mut forms = vec![
            ("Macro".into(), AForm::Macro(Default::default())),
            ("Point".into(), AForm::Point(Default::default())),
            ("Search area".into(), AForm::SearchArea(Default::default())),
            ("Item".into(), AForm::Item(Default::default())),
            ("Mask".into(), AForm::Mask(Default::default())),
            (
                "Overlay button".into(),
                AForm::OverlayButton(Default::default()),
            ),
        ];
        let actions = ActionType::ALL.iter();
        forms.extend(actions.map(|ty| (format!("{ty:?}"), AForm::Action(ActionKind::blank(*ty)))));
        forms
    }

    /// Every small field of every form, showing the widest of its
    /// choices or its range's end.
    fn widest_forms() -> Vec<(String, Box<dyn sqyre_domain::Visit>)> {
        use sqyre_domain::{FieldMut, NumberMut};

        let forms = every_form().into_iter();
        let mut forms: Vec<_> = forms.map(|(name, form)| (name, form.boxed())).collect();
        for (_, form) in &mut forms {
            form.visit_mut(&mut |_, field| match field {
                FieldMut::Enum(value) => {
                    let choices = value.choices().iter();
                    let widest = choices.max_by_key(|choice| choice.label.len());
                    value.set_wire(widest.expect("a choice").wire);
                }
                FieldMut::Bounded(NumberMut::Int(value), range) => *value = range.max as i32,
                FieldMut::Bounded(NumberMut::Float(value), range) => *value = range.max,
                FieldMut::Positive(value) => *value = std::num::NonZeroU32::MAX,
                FieldMut::FixedColor(value) => *value = Some(sqyre_domain::Rgb::WHITE),
                _ => {}
            });
        }
        forms
    }

    /// In every form at every width, each value has a line of its own, all
    /// share one left and one right edge, and lines are at least a gap apart
    /// (`layout.md`).
    #[test]
    fn a_forms_values_share_their_edges_at_every_width() {
        use sqyre_domain::FieldKind;

        let mut checked = 0;
        for width in [200.0, 260.0, 320.0, 420.0, 600.0, 1200.0] {
            for (name, form) in widest_forms() {
                let mut fields: Vec<&'static str> = Vec::new();
                form.visit(&mut |spec, _| {
                    let one_pair = !matches!(
                        spec.kind,
                        FieldKind::OneOf(_)
                            | FieldKind::Nested(_)
                            | FieldKind::Rows(_)
                            | FieldKind::Keyed(..)
                            | FieldKind::Action
                            | FieldKind::Actions
                            | FieldKind::Keys
                            | FieldKind::Refs(_)
                    );
                    fields.extend(one_pair.then_some(spec.label));
                });
                let mut harness = Harness::with_size(TestApp::new(AnyForm(form)), [width, 2500.0]);
                harness.run_steps(2);
                harness.open_advanced();
                if name == "Overlay button" {
                    harness.audit_shot(&format!("form-overlay-button-{width}"));
                }
                // Where every value stands. One under its name may be wider.
                let mut edges: Option<egui::Rangef> = None;
                // How far in the texts start.
                let mut inset: Option<f32> = None;
                let ticks = harness.inner.query_all_by_role(egui::Role::CheckBox);
                let ticks: Vec<_> = ticks.map(|tick| tick.rect().center()).collect();
                let mut lines: Vec<egui::Rangef> = Vec::new();
                for label in fields {
                    let what = format!("{name} at {width}: {label}");
                    let Some(pair) = harness.field_pair_frame(label) else {
                        continue;
                    };
                    let edges = edges.get_or_insert(pair.x_range());
                    let off = (edges.min - pair.left()).abs();
                    let off = off.max((edges.max - pair.right()).abs());
                    assert!(off < 1.0, "{what}: {pair:?}, not {edges:?}");
                    let line = pair.y_range();
                    let shared = lines.iter().any(|other| other.intersects(line));
                    assert!(!shared, "{what} has no line of its own");
                    lines.push(line);
                    // What is set by a tick starts after it.
                    let ticked = ticks.iter().any(|tick| pair.contains(*tick));
                    if let Some(found) = harness.text_inset(pair).filter(|_| !ticked) {
                        let same = *inset.get_or_insert(found);
                        let off = (found - same).abs();
                        assert!(off < 0.6, "{what}: its text is {found} in, not {same}");
                    }
                    checked += 1;
                }
                let faults = harness.layout_faults();
                assert!(faults.is_empty(), "{name} at {width}: {faults:?}");
            }
        }
        assert!(checked > 400, "the forms' pairs were found: {checked}");
    }

    /// A colour's button opens a picker that writes what is pressed in
    /// it, and opening it changes nothing (`fields.md`).
    #[test]
    fn every_colour_of_a_form_has_a_picker() {
        use sqyre_domain::{ColorSource, FindPixel, OverlayButton, Rgb};

        fn pick<T: sqyre_domain::Visit + Clone + PartialEq + std::fmt::Debug>(
            value: T,
            label: &str,
        ) -> T {
            let mut harness = Harness::with_size(form_app(value.clone()), [900.0, 1600.0]);
            harness.run_steps(3);
            harness.open_advanced();
            let button = format!("Pick {label}");
            harness.click_label(&button);
            harness.run_steps(4);
            assert_eq!(harness.state().view.value, value, "{label}: only opened");
            let picker = harness.surface_rect(egui::Order::Foreground);
            // Right of the middle of the square, and then the same place
            // again: the picker stays open.
            for _ in 0..2 {
                harness.click_at([picker.left() + 180.0, picker.top() + 180.0]);
                harness.run_steps(2);
                assert_ne!(harness.state().view.value, value, "{label}: picked");
            }
            harness.audit_shot(&format!("color-picker-{label}"));
            harness.state().view.value.clone()
        }

        for source in [
            ColorSource::Rgb(Rgb::new(16, 32, 48)),
            ColorSource::Unset,
            ColorSource::parse("{Shade}"),
            ColorSource::parse("red"),
        ] {
            let find = FindPixel {
                target_color: source,
                ..FindPixel::default()
            };
            let picked = pick(find, "Target color").target_color;
            assert!(matches!(picked, ColorSource::Rgb(_)), "{picked:?}");
        }
        for label in [
            "Border color",
            "Background color",
            "Icon color",
            "Icon hover color",
        ] {
            let button = pick(OverlayButton::default(), label);
            let colors = [
                button.border_color,
                button.bg_color,
                button.icon_color,
                button.icon_hover_color,
            ];
            assert_eq!(colors.iter().flatten().count(), 1, "{label}: only its own");
        }
    }

    /// The items a field holds use the whole width of its form, and its
    /// entry box stays beside its picker while there is room
    /// (`fields.md`).
    #[test]
    fn held_items_fill_the_width_of_their_form() {
        use sqyre_domain::{ActionKind, ActionType};

        for width in [290.0, 420.0, 600.0] {
            let mut app = form_app(ActionKind::blank(ActionType::ImageSearch));
            let cells = (0..12).map(|index| {
                let name = format!("Item {index}");
                let cell = crate::TargetCell {
                    name: name.clone(),
                    tint: crate::TargetTint::None,
                    variants: Default::default(),
                };
                (sqyre_domain::ItemRef::parse(&format!("Game~{name}")), cell)
            });
            let group = crate::TargetGroup {
                title: "Items".into(),
                tint: crate::TargetTint::None,
                cells: cells.collect(),
                others: Vec::new(),
            };
            app.cx.set_target_groups(vec![group].into());
            let mut harness = Harness::with_size(app, [width, 2000.0]);
            harness.run_steps(3);
            harness.audit_shot(&format!("form-items-{width}"));
            let rects: Vec<[f32; 4]> = (0..12)
                .map(|index| {
                    harness
                        .label_rect(&format!("Item {index}"))
                        .expect("a cell")
                })
                .collect();
            let on_first = rects.iter().filter(|rect| rect[1] == rects[0][1]);
            let end = on_first.map(|rect| rect[2]).fold(0.0, f32::max);
            let cell = rects[0][2] - rects[0][0];
            assert!(rects[0][0] < cell / 2.0, "at {width}: {:?}", rects[0]);
            assert!(
                rects[11][1] == rects[0][1] || width - end < cell * 1.5,
                "at {width}: the first row ends at {end}"
            );
            assert!(!harness.has_label("Items by name"), "no entry box");
            let picker = harness.nth_picker("Items", 0).rect();
            assert!(picker.right() <= width, "at {width}: {picker:?}");
        }
    }

    /// The names `form` shows beside one pair, those of its nested groups'
    /// fields too.
    fn shown_names(form: &dyn sqyre_domain::Visit, names: &mut Vec<&'static str>) {
        use sqyre_domain::FieldRef;

        form.visit(&mut |spec, field| match field {
            FieldRef::Nested(inner) => shown_names(inner, names),
            // A pair for each entry they hold, or their entries' forms.
            FieldRef::Keys(_) | FieldRef::Rows(_) | FieldRef::Keyed(_) | FieldRef::Action(_) => {}
            _ => names.push(spec.label),
        });
    }

    /// The names of `form` with no value on their line in a panel `width`
    /// wide. No value leaves the panel.
    fn values_under_names(
        form: Box<dyn sqyre_domain::Visit>,
        width: f32,
        shot: Option<&str>,
    ) -> Vec<&'static str> {
        let mut names = Vec::new();
        shown_names(&*form, &mut names);
        let mut harness = Harness::with_size(TestApp::new(AnyForm(form)), [width, 1200.0]);
        harness.run_steps(2);
        harness.open_advanced();
        if let Some(shot) = shot {
            harness.audit_shot(shot);
        }
        let pairs = harness.pair_frames();
        assert!(pairs.iter().all(|pair| pair.right() <= width), "{pairs:?}");
        names.retain(|name| harness.has_label(name) && harness.field_pair_frames(name).is_empty());
        names
    }

    /// In a panel a little narrower than it starts, every value stands
    /// beside its name (`layout.md`).
    #[test]
    fn every_value_stands_beside_its_name_in_a_panel_as_it_starts() {
        let width = sqyre_theme::Size::FormPanel.points() - 10.0;
        let mut under = Vec::new();
        for (form_name, form) in widest_forms() {
            let shot = (form_name == "ImageSearch").then_some("form-start-width");
            let names = values_under_names(form, width, shot);
            under.extend(names.into_iter().map(|name| (form_name.clone(), name)));
        }
        assert!(under.is_empty(), "{under:?}");
    }

    /// Where a value has no room beside its name it stands on the line
    /// under it, and the narrower ones stay beside theirs (`layout.md`).
    #[test]
    fn a_value_with_no_room_beside_its_name_stands_under_it() {
        use sqyre_domain::{ActionKind, ActionType};

        let form = Box::new(ActionKind::blank(ActionType::ImageSearch));
        let under = values_under_names(form, 180.0, Some("form-names-above"));
        for (name, is_under) in [("Search area", true), ("Tolerance", false), ("Blur", false)] {
            assert_eq!(under.contains(&name), is_under, "{name}: {under:?}");
        }
    }

    /// The + under every field of rows adds an empty one at the end, and
    /// a row's own remove takes it out (`fields.md`).
    #[test]
    fn every_rows_field_adds_and_removes_rows() {
        use sqyre_domain::{ActionKind, Condition, FieldRef, Loop, Visit as _};

        fn rows(kind: &ActionKind, label: &str) -> usize {
            let mut count = None;
            let mut find = |spec: &sqyre_domain::FieldSpec, field: FieldRef<'_>| {
                if let (true, FieldRef::Rows(rows)) = (spec.label == label, field) {
                    count = Some(rows.len());
                }
            };
            kind.visit(&mut |spec, field| match field {
                FieldRef::Nested(inner) | FieldRef::Toggle(Some(inner)) => inner.visit(&mut find),
                field => find(spec, field),
            });
            count.expect("the kind has the field")
        }

        let looped = ActionKind::Loop(Loop {
            condition: Some(Condition::default()),
            ..Loop::default()
        });
        for (kind, label) in [
            (ActionKind::Conditional(Default::default()), "Clauses"),
            (looped, "Clauses"),
            (ActionKind::SetVariable(Default::default()), "Assignments"),
            (ActionKind::ForEachRow(Default::default()), "Sources"),
            (ActionKind::Prompt(Default::default()), "Questions"),
        ] {
            let mut harness = Harness::with_size(form_app(kind), [500.0, 900.0]);
            harness.run_steps(3);
            let add = format!("Add {label}");
            let before = rows(&harness.state().view.value, label);
            for added in 1..=2 {
                harness.click_label(&add);
                harness.run_steps(2);
                assert_eq!(rows(&harness.state().view.value, label), before + added);
            }
            let edits = harness.state().intents.iter();
            let edits = edits.filter(|intent| matches!(intent, Intent::Edited(_)));
            assert_eq!(edits.count(), 2, "{label}: each row added is an edit");
            let last = format!("Remove {label} {}", before + 2);
            let last_row = harness.label_rect(&last).expect("the last row's remove");
            let plus = harness.label_rect(&add).expect("the +");
            assert!(plus[1] >= last_row[3], "{label}: the + is under the rows");
            let dark = harness.on_stripes(&[last.as_str(), add.as_str()]);
            assert_ne!(dark[0], dark[1], "{label}: the + is a row of its own");
            harness.audit_shot(&format!("form-rows-{label}"));
            harness.click_label(&last);
            harness.run_steps(2);
            assert_eq!(rows(&harness.state().view.value, label), before + 1);
        }
    }

    /// A Prompt's questions stand one below the other, and so do the fields
    /// of each, filling the entry beside its remove button (`layout.md`).
    #[test]
    fn the_entries_of_a_rows_block_fill_the_panel() {
        use sqyre_domain::{ActionKind, Prompt, PromptQuestion};

        for width in [200.0, 260.0, 1200.0] {
            let questions = vec![PromptQuestion::default(); 3];
            let prompt = ActionKind::Prompt(Prompt {
                questions,
                ..Prompt::default()
            });
            let mut harness = Harness::with_size(form_app(prompt), [width, 2000.0]);
            harness.run_steps(3);
            let fields =
                ["Label", "Variable", "Ask for"].map(|label| harness.field_pair_frames(label));
            let mut last = f32::NEG_INFINITY;
            for question in 0..3 {
                let remove = format!("Remove Questions {}", question + 1);
                let remove = harness.rect_of(egui::Role::Button, &remove);
                let first = fields[0][question];
                let centres = (first.center().y - remove.center().y).abs();
                assert!(centres < 1.0, "at {width}: {remove:?} beside {first:?}");
                for pairs in &fields {
                    let pair = pairs[question];
                    assert_eq!(pair.x_range(), first.x_range(), "at {width}");
                    assert!(remove.right() < pair.left(), "at {width}: {pair:?}");
                    assert!(width - pair.right() < 20.0, "at {width}: {pair:?}");
                    assert!(pair.top() > last, "at {width}: {pair:?} under {last}");
                    last = pair.bottom();
                }
            }
            harness.audit_shot(&format!("form-prompt-{width}"));
        }
    }

    /// Content no layout can make fit scrolls sideways in its panel's
    /// scroll area (`layout.md`); content that fits does not.
    #[test]
    fn only_content_too_wide_for_its_panel_scrolls_sideways() {
        let ctx = egui::Context::default();
        for (content, scrolls) in [(100.0, false), (900.0, true)] {
            let mut left = 0.0;
            for frame in 0..6 {
                let mut events = vec![egui::Event::PointerMoved(egui::pos2(50.0, 50.0))];
                if frame > 1 {
                    events.push(egui::Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: egui::vec2(-60.0, 0.0),
                        phase: egui::TouchPhase::Move,
                        source: egui::MouseWheelSource::Unknown,
                        modifiers: egui::Modifiers::NONE,
                    });
                }
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(300.0, 200.0),
                    )),
                    events,
                    ..Default::default()
                };
                ctx.run_ui(input, |ui| {
                    ui.push_id(scrolls, |ui| {
                        crate::widgets::list::scroll_vertical(ui, |ui| {
                            left = ui.allocate_space(egui::vec2(content, 20.0)).1.left();
                        });
                    });
                })
                .textures_delta
                .clear();
            }
            assert_eq!(left < 0.0, scrolls, "{content} wide: left edge at {left}");
        }
    }

    /// A row or form that fills its panel shows no horizontal bar, even
    /// when the display scale is not a whole number (`layout.md`). A row
    /// wider than the panel still does.
    #[test]
    fn a_fitting_panel_shows_no_horizontal_bar_at_a_fractional_scale() {
        struct FitRoot {
            wide: bool,
        }
        impl View for FitRoot {
            fn show(&mut self, cx: &mut ShowCx<'_>) {
                cx.scroll_vertical(|cx| {
                    cx.horizontal_scrolled(|cx| {
                        let width = if self.wide {
                            2000.0
                        } else {
                            cx.ui().available_width()
                        };
                        cx.ui().allocate_space(egui::vec2(width, 20.0));
                    });
                    let width = cx.ui().available_width();
                    cx.ui().allocate_space(egui::vec2(width, 20.0));
                });
            }
        }

        let horizontal =
            |harness: &Harness<TestApp<FitRoot>>| harness.sideways_scrollbar_rects().len();

        let mut fitting = Harness::new(TestApp::new(FitRoot { wide: false }));
        fitting.set_pixels_per_point(1.25);
        fitting.run_steps(6);
        assert_eq!(
            horizontal(&fitting),
            0,
            "a fitting panel shows no horizontal bar: {:?}",
            fitting.scrollbar_rects()
        );

        let mut wide = Harness::new(TestApp::new(FitRoot { wide: true }));
        wide.set_pixels_per_point(1.25);
        wide.run_steps(6);
        assert!(
            horizontal(&wide) > 0,
            "a row wider than the panel still scrolls: {:?}",
            wide.scrollbar_rects()
        );
    }

    /// A problem mark takes its room at the right end of its field's pair
    /// and moves no other (`layout.md`).
    #[test]
    fn a_mark_takes_its_room_from_its_own_pair() {
        use sqyre_domain::{ActionKind, ActionType};

        let problems = std::sync::Arc::new(parking_lot::Mutex::new(Problems::new()));
        let mut app = form_app(ActionKind::blank(ActionType::ImageSearch));
        app.cx = FrameCx::new(problems.clone());
        let mut harness = Harness::with_size(app, [600.0, 900.0]);
        harness.run_steps(3);
        let pairs = |harness: &Harness<_>| {
            ["Tolerance", "Search area"].map(|label| harness.field_pair_frame(label).expect(label))
        };
        let clean = pairs(&harness);
        let field = Path::root().child(crate::path::Segment::Field("tolerance"));
        problems.lock().error(field, "bad tolerance");
        harness.run_steps(3);
        let marked = pairs(&harness);
        assert_eq!(marked[1], clean[1], "its neighbour stays");
        assert_eq!(marked[0].left(), clean[0].left());
        let mark = harness.label_rects("Error: bad tolerance")[0];
        assert!(mark[0] >= marked[0].right(), "{mark:?}");
        assert!((mark[2] - clean[0].right()).abs() < 1.0, "{mark:?}");
    }

    /// A number starts at the left of its pair, and at the same place while
    /// it is dragged and typed (`layout.md`).
    #[test]
    fn a_number_keeps_its_place_while_it_is_changed() {
        let search = sqyre_domain::ActionKind::blank(sqyre_domain::ActionType::ImageSearch);
        let mut harness = Harness::with_size(form_app(search), [600.0, 900.0]);
        harness.run_steps(3);
        let pair = harness.field_pair_frame("Tolerance").expect("its pair");
        let shown = harness.text_inset(pair).expect("the number");
        assert!(shown < 20.0, "it starts at the left: {shown}");
        let at = [pair.left() + 60.0, pair.center().y];
        harness.press(false, egui::TouchPhase::Start, at, 1);
        for step in 1..4 {
            let to = [at[0] - 8.0 * step as f32, at[1]];
            harness.press(false, egui::TouchPhase::Move, to, 1);
            harness.run_steps(1);
            assert_eq!(harness.text_inset(pair), Some(shown), "dragged");
            harness.audit_shot("form-number-dragged");
        }
        harness.press(false, egui::TouchPhase::End, at, 1);
        harness.run_steps(2);
        harness.click_at(at);
        harness.run_steps(3);
        let mut numbers = harness.inner.query_all_by_label("Tolerance");
        assert!(numbers.any(|node| node.is_focused()), "it is typed in");
        drop(numbers);
        harness.audit_shot("form-number-typed");
        let typed = harness.text_inset(pair).expect("the number");
        assert!((typed - shown).abs() < 0.6, "typed: {typed}, not {shown}");
    }

    /// Typing in a field moves none of the others, and its box keeps its
    /// width (`layout.md`).
    #[test]
    fn typing_in_a_small_field_moves_no_other() {
        let area = sqyre_domain::SearchArea::default();
        let mut harness = Harness::with_size(form_app(area), [600.0, 900.0]);
        harness.run_steps(3);
        let others = |harness: &Harness<_>| {
            ["Left", "Top", "Right", "Bottom", "Rows", "Cols"]
                .map(|label| harness.field_pair_frame(label))
        };
        let before = others(&harness);
        assert!(before.iter().all(Option::is_some), "{before:?}");
        harness.click_label("Use a variable for Left");
        harness.run_steps(2);
        harness.click_label("Type an expression");
        harness.run_steps(3);
        assert_eq!(others(&harness), before, "the switch to text moves none");
        harness.type_into_text_box("Left", "{inventoryleft} + {column} * 48");
        harness.run_steps(3);
        assert_eq!(others(&harness), before);
        harness.audit_shot("form-field-typed");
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
        let mut harness = Harness::new(form_app(meta));
        harness.run_steps(2);
        assert_form_labels(&mut harness, &expected, "MacroMeta");

        let point = Point::default();
        let expected = visible_label_counts(&point);
        let mut harness = Harness::new(form_app(point));
        harness.run_steps(2);
        assert_form_labels(&mut harness, &expected, "Point");
    }

    struct SearchRoot {
        query: String,
        sort: ListSort,
        persisted: Option<ListSort>,
        saved_queries: Vec<String>,
    }

    impl View for SearchRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.search_row(
                "things",
                &[],
                Some(Command::New),
                &mut self.query,
                &mut self.sort,
                Some(true),
            );
        }
    }

    /// A search row whose sort choice persists the way settings
    /// will: it is saved when the search row reports a change,
    /// and a fresh app loads it back.
    fn search_app(persisted: Option<ListSort>) -> TestApp<SearchRoot> {
        TestApp::new(SearchRoot {
            query: String::new(),
            sort: persisted.unwrap_or_default(),
            persisted,
            saved_queries: Vec::new(),
        })
        .on_intent(|root, intent| {
            if matches!(
                intent,
                Intent::Edited(path)
                    if path.segments().iter().any(|s| matches!(s, crate::path::Segment::Field("search")))
            ) {
                root.persisted = Some(root.sort);
                root.saved_queries.push(root.query.clone());
            }
        })
    }

    #[test]
    fn a_search_sorts_from_its_magnifier() {
        let mut harness = Harness::new(search_app(None));
        harness.run_steps(2);
        assert!(harness.has_label("Search things"), "search field renders");
        assert!(
            harness.has_label("Sort things: A to Z"),
            "sort starts A to Z"
        );
        assert!(
            harness.has_label("New things"),
            "New sits in the search row"
        );
        harness.audit_shot("search-row");

        let field = harness.label_rect("Search things");
        harness.click_label("Sort things: A to Z");
        harness.run_steps(3);
        assert!(harness.has_label("A to Z"));
        harness.audit_shot("sort-menu");
        harness.click_label("Z to A");
        harness.run_steps(3);
        assert!(!harness.has_label("A to Z"), "a pick closes the menu");
        assert_eq!(harness.label_rect("Search things"), field, "no resize");
        assert_eq!(harness.state().sort, ListSort::Descending);
        assert_eq!(
            harness.state().persisted,
            Some(ListSort::Descending),
            "the pick saved the choice (as settings will)"
        );
        assert!(harness.has_label("Sort things: Z to A"));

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
        let mut restarted = Harness::new(search_app(saved));
        restarted.run_steps(1);
        assert!(
            restarted.has_label("Sort things: Z to A"),
            "the choice survived"
        );
    }

    #[test]
    fn a_sort_is_picked_by_keyboard() {
        let mut harness = Harness::new(search_app(None));
        harness.run_steps(2);
        harness.focus_label("Sort things: A to Z");
        harness.press_test_key(TestKey::Enter);
        harness.run_steps(3);
        assert!(harness.has_label("Z to A"), "Enter opens it");
        for _ in 0..2 {
            harness.press_test_key(TestKey::ArrowDown);
            harness.run_steps(2);
        }
        harness.press_test_key(TestKey::Enter);
        harness.run_steps(3);
        assert_eq!(harness.state().sort, ListSort::Descending);
        assert!(harness.label_is_focused("Sort things: Z to A"));
    }

    /// The search field is one bordered pair (`layout.md`): its
    /// width never changes when Clear appears, and Clear sits
    /// inside the field's row at its right edge.
    #[test]
    fn search_field_width_is_stable_and_clear_sits_inside() {
        let mut harness = Harness::new(search_app(None));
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
        let mut harness = Harness::new(TestApp::new(HintRoot {
            query: String::new(),
        }));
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
        let mut harness = Harness::new(search_app(None));
        harness.run_steps(2);
        let early = harness
            .label_rect("Search things")
            .expect("the search field renders");
        let sort = harness
            .label_rect("Sort things: A to Z")
            .expect("the magnifier renders");
        harness.run_steps(8);
        let later = harness
            .label_rect("Search things")
            .expect("the search field still renders");
        let sort_later = harness
            .label_rect("Sort things: A to Z")
            .expect("the magnifier still renders");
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

    /// New stands in the search field at its right end, after the Clear
    /// slot. In a panel too narrow for the field and Expand all, that
    /// stands under the field, inside the panel (`layout.md`).
    #[test]
    fn new_ends_the_search_field_and_expand_drops_under_it_in_a_narrow_panel() {
        for (width, dropped) in [(100.0, true), (400.0, false)] {
            let mut harness = Harness::with_size(search_app(None), [width, 300.0]);
            harness.run_steps(3);
            let field = harness.pair_frames()[0];
            assert!(field.right() <= width + 1.0, "at {width}: {field:?}");
            let new = harness.label_rect("New things").expect("its New");
            assert!(
                field.contains_rect(egui::Rect::from_min_max(
                    egui::pos2(new[0], new[1]),
                    egui::pos2(new[2], new[3]),
                )),
                "at {width}: {new:?} in {field:?}"
            );
            let expand = harness.label_rect("Expand all").expect("its toggle");
            assert!(expand[2] <= width + 1.0, "at {width}: {expand:?}");
            assert_eq!(expand[1] >= field.bottom(), dropped, "at {width}");
            harness.type_into_label("Search things", "x");
            harness.run_steps(2);
            let clear = harness.label_rect("Clear search").expect("Clear");
            assert!(clear[2] <= new[0], "at {width}: {clear:?} before {new:?}");
            assert_eq!(harness.label_rect("New things"), Some(new), "at {width}");
        }
    }

    /// Form rows align on the field pair (`layout.md`):
    /// a short-named field's pair and a longer one's start at
    /// the same x, and the field icon shares its editor's centre.
    #[test]
    fn form_rows_align_on_the_field_icon() {
        use sqyre_domain::{ActionKind, ActionType};

        let blank = ActionKind::blank(ActionType::ImageSearch);
        let mut harness = Harness::new(form_app(blank));
        harness.run_steps(2);
        harness.open_advanced();
        let by_role = |role: egui::accesskit::Role, label: &str| {
            let node = harness
                .inner
                .query_all_by_role_and_label(role, label)
                .next()
                .unwrap_or_else(|| panic!("{label} renders"));
            let r = node.rect();
            [r.min.x, r.min.y, r.max.x, r.max.y]
        };
        let stepper = by_role(egui::accesskit::Role::SpinButton, "Tolerance");
        let first_icon = by_role(egui::accesskit::Role::Label, "Tolerance");
        let area_icon = by_role(egui::accesskit::Role::Label, "Search area");
        assert!(
            (first_icon[0] - area_icon[0]).abs() < 1.0,
            "sections start at one x: {first_icon:?} vs {area_icon:?}"
        );
        assert!(
            stepper[0] > first_icon[2],
            "the editor sits after its field icon: {stepper:?} vs {first_icon:?}"
        );
        let icon_centre = (first_icon[1] + first_icon[3]) / 2.0;
        let editor_centre = (stepper[1] + stepper[3]) / 2.0;
        assert!(
            (icon_centre - editor_centre).abs() < 1.0,
            "the field icon shares its editor's vertical centre: {first_icon:?} vs {stepper:?}"
        );
    }

    /// A separator stands between a pair's leading icon and its
    /// editor, one density gap from each, in a form field's pair
    /// and in the search field alike (`layout.md`).
    #[test]
    fn a_separator_stands_between_a_pairs_icon_and_its_editor() {
        let gap = sqyre_theme::Theme::brand().space(sqyre_theme::Space::Sm);

        let prompt = sqyre_domain::Prompt {
            questions: vec![Default::default()],
            ..Default::default()
        };
        let mut form = Harness::new(form_app(sqyre_domain::ActionKind::Prompt(prompt)));
        form.run_steps(2);
        let icon = form
            .inner
            .query_all_by_role_and_label(egui::accesskit::Role::Label, "Label")
            .next()
            .expect("the Label icon renders")
            .rect();
        let entry = form
            .inner
            .query_all_by_role_and_label(egui::accesskit::Role::TextInput, "Label")
            .next()
            .expect("the Label entry renders")
            .rect();
        let entry = [entry.min.x, entry.min.y, entry.max.x, entry.max.y];
        let lines = form.lines_across(entry);
        let between: Vec<f32> = lines
            .into_iter()
            .filter(|x| (icon.max.x..entry[0]).contains(x))
            .collect();
        let [line] = between[..] else {
            panic!("one separator between icon and editor: {between:?}");
        };
        assert!(
            (line - icon.max.x - gap).abs() <= 1.0 && (entry[0] - line - gap).abs() <= 1.0,
            "one gap each side: {icon:?} | {line} | {entry:?}"
        );

        let mut search = Harness::new(search_app(None));
        search.run_steps(2);
        let editor = search
            .label_rect("Search things")
            .expect("the search field renders");
        let lines = search.lines_across(editor);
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
        let mut harness = Harness::new(form_app(blank));
        harness.run_steps(2);
        harness.open_advanced();
        let blur = |harness: &Harness<TestApp<FormRoot<ActionKind>>>| match &harness.state().value {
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

    /// A point's X is a number entry while it holds a number
    /// (`fields.md`): it steps by the split S, its button picks a
    /// variable, and the way back puts the number it held.
    #[test]
    fn a_number_or_expression_field_switches_between_number_and_variable() {
        use sqyre_domain::{Point, ScalarValue};

        let point = Point {
            x: ScalarValue::Int(10),
            ..Point::default()
        };
        let mut app = form_app(point);
        app.cx.set_variable_names(vec!["target".into()], Vec::new());
        let mut harness = Harness::new(app);
        harness.run_steps(2);
        let x = |harness: &Harness<TestApp<FormRoot<Point>>>| harness.state().value.x.clone();
        harness.click_label("Increase X");
        harness.run_steps(2);
        assert_eq!(x(&harness), ScalarValue::Int(11), "a number steps");

        harness.click_label("Use a variable for X");
        harness.run_steps(2);
        harness.click_label("{target}");
        harness.run_steps(2);
        assert_eq!(x(&harness), ScalarValue::String("{target}".into()));
        assert!(
            harness.label_rect("Increase X").is_none(),
            "a variable is text, with no split S"
        );

        harness.click_label("Use a number for X");
        harness.run_steps(2);
        assert_eq!(x(&harness), ScalarValue::Int(11), "the number it held");

        harness.click_label("Use a variable for X");
        harness.run_steps(2);
        harness.click_label("Type an expression");
        harness.run_steps(2);
        assert_eq!(x(&harness), ScalarValue::Null, "an empty box to type in");
        harness.type_into_text_box("X", "{target} + 5");
        harness.run_steps(2);
        assert_eq!(x(&harness), ScalarValue::String("{target} + 5".into()));
    }

    /// The centre of a node labelled `label`.
    fn centre<A: App>(harness: &Harness<A>, label: &str) -> [f32; 2] {
        let [left, top, right, bottom] = harness.label_rect(label).expect(label);
        [(left + right) / 2.0, (top + bottom) / 2.0]
    }

    /// A finger cannot hover (`surfaces.md`): holding it on a button shows
    /// the button's name until it lifts, and does not press the button.
    #[test]
    fn holding_a_finger_on_a_button_shows_its_name() {
        let mut harness = Harness::on_phone(counter_app());
        let button = centre(&harness, "Stop here");
        harness.finger_down(button, 1);
        assert_eq!(harness.label_rects("Stop here").len(), 1, "not at once");
        harness.finger_lifts(button);
        assert_eq!(harness.state().clicks, 1, "a tap presses it");

        harness.finger_down(button, 6);
        assert!(harness.label_rects("Stop here").len() > 1, "the name shows");
        harness.finger_lifts(button);
        assert_eq!(harness.label_rects("Stop here").len(), 1, "then goes");
        assert_eq!(harness.state().clicks, 1, "holding is no press");
    }

    /// A press beside a button is the button's within a finger's reach on
    /// a phone, and only within egui's few points elsewhere (`layout.md`).
    #[test]
    fn a_finger_beside_a_button_presses_it() {
        for (phone, clicks) in [(true, 1), (false, 0)] {
            let mut harness = if phone {
                Harness::on_phone(counter_app())
            } else {
                Harness::with_size(counter_app(), [411.0, 914.0])
            };
            harness.run_steps(2);
            let [left, _, _, _] = harness.label_rect("Stop here").expect("the button");
            let [_, y] = centre(&harness, "Stop here");
            let beside = [left - 8.0, y];
            harness.finger_down(beside, 1);
            harness.finger_lifts(beside);
            assert_eq!(harness.state().clicks, clicks, "phone: {phone}");
        }
    }

    struct MenuRoot {
        id: sqyre_domain::EntityId<sqyre_domain::kind::Macro>,
    }

    impl View for MenuRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let path = Path::macro_(self.id);
            let outcome = cx.menu_row(
                &path,
                "Farm",
                false,
                sqyre_domain::EntityKind::Macro,
                crate::RowPicture::default(),
            );
            if outcome.clicked {
                cx.intent(Intent::Select(path));
            }
        }
    }

    #[test]
    fn row_menu_opens_on_secondary_click_and_picks_a_command() {
        let mut harness = Harness::new(TestApp::new(MenuRoot {
            id: sqyre_domain::EntityId::new(),
        }));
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

    #[test]
    fn update_strip_saves_only_while_dirty_and_names_its_target() {
        let mut harness = Harness::new(TestApp::new(StripRoot { dirty: false }));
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

    struct MarkRoot {
        mark: Option<crate::ProblemMark>,
        text: String,
    }

    impl View for MarkRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let mark = self.mark.as_ref();
            cx.marked_row(mark, |cx| cx.selectable_row(&"Long row ".repeat(40), false));
            let theme = cx.theme();
            let width = cx.ui().available_width();
            let mut sink = Vec::new();
            crate::widgets::form_pair_frame(cx.ui(), theme, width, mark, &mut sink, |ui| {
                crate::widgets::singleline_bounded_frameless_response(
                    ui,
                    "Entry",
                    &mut self.text,
                    0.0,
                );
            });
        }
    }

    /// A mark stands after a row and after a field, in the same row
    /// and inside the window; one that appears while the field is
    /// typed in leaves it the keyboard.
    #[test]
    fn a_problem_mark_stands_beside_its_row_and_field_and_keeps_focus() {
        let mut harness = Harness::with_size(
            TestApp::new(MarkRoot {
                mark: None,
                text: String::new(),
            }),
            [240.0, 200.0],
        );
        harness.run_steps(2);
        harness.focus_label("Entry");
        harness.run_steps(2);
        assert!(harness.label_is_focused("Entry"));
        for (mark, text) in [
            (
                crate::ProblemMark::warning(crate::Path::root(), "careful"),
                "Warning: careful",
            ),
            (
                crate::ProblemMark::error(crate::Path::root(), "bad blur"),
                "Error: bad blur",
            ),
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

    /// A click on a problem mark asks to go to the problem it stands for.
    #[test]
    fn a_problem_mark_asks_to_go_to_its_problem() {
        let target = Path::named("blur");
        let mut harness = Harness::with_size(
            TestApp::new(MarkRoot {
                mark: Some(crate::ProblemMark::error(target.clone(), "bad blur")),
                text: String::new(),
            }),
            [240.0, 200.0],
        );
        harness.run_steps(2);
        harness.click_label("Error: bad blur");
        harness.run_steps(1);
        assert!(
            harness
                .state()
                .intents
                .iter()
                .any(|intent| matches!(intent, Intent::GoTo(path) if path == &target)),
            "the mark asks to go to its problem: {:?}",
            harness.state().intents
        );
    }

    struct PopRoot {
        newest: u64,
        seen: u64,
    }

    impl View for PopRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.show_problem_once(self.newest, &mut self.seen, "Boom");
            cx.text("Status");
        }
    }

    /// A new problem pops its tooltip once (I17): the frame it
    /// appears, and not the next, and the watermark moves with it.
    #[test]
    fn problem_pops_once_when_it_is_new() {
        let mut harness = Harness::new(TestApp::new(PopRoot { newest: 0, seen: 0 }));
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

    struct MaskRoot {
        mask: sqyre_domain::Mask,
        preview_bytes: Option<Vec<u8>>,
        zoom: crate::ImageViewState,
        scrim: crate::MaskScrimState,
    }

    impl View for MaskRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            crate::MaskEditor {
                mask: &mut self.mask,
                preview_bytes: self.preview_bytes.as_deref(),
                zoom: &mut self.zoom,
                scrim_state: &mut self.scrim,
            }
            .show(cx);
        }
    }

    fn mask_app() -> TestApp<MaskRoot> {
        let png = png_bytes(16, 16, &vec![200u8; 16 * 16 * 4]);
        TestApp::new(MaskRoot {
            mask: sqyre_domain::Mask::default(),
            preview_bytes: Some(png),
            zoom: crate::ImageViewState::default(),
            scrim: Default::default(),
        })
    }

    #[test]
    fn mask_editor_shows_geometry_and_preview() {
        let mut harness = Harness::new(mask_app());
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
        harness.audit_shot("mask-editor");
    }

    struct ImageViewRoot {
        bytes: Vec<u8>,
        state: crate::ImageViewState,
    }

    impl View for ImageViewRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let (
                ui,
                Rest {
                    theme, textures, ..
                },
            ) = cx.split();
            crate::widgets::image_view::image_view(
                ui,
                textures,
                &mut self.state,
                &self.bytes,
                crate::widgets::image_view::PreviewBox {
                    size: egui::vec2(200.0, 150.0),
                    edge: crate::widgets::image_view::Edge::Checkered,
                    alt: "Preview",
                },
                theme,
            );
        }
    }

    #[test]
    fn image_view_renders_its_alt_name() {
        let png = png_bytes(32, 32, &vec![120u8; 32 * 32 * 4]);
        let mut harness = Harness::new(TestApp::new(ImageViewRoot {
            bytes: png,
            state: crate::ImageViewState::default(),
        }));
        harness.run_steps(1);
        assert!(harness.has_label("Preview"), "the preview renders named");
        // Wheel zoom itself is unit-tested against a raw context in
        // image_view.rs (the harness input plumbing does not carry
        // a synthetic wheel through); here the widget renders.
        harness.audit_shot("image-view");

        // A white picture, whole and then zoomed past its box: the ring
        // round each is there to be looked at.
        let white = png_bytes(32, 32, &[255u8; 32 * 32 * 4]);
        harness.state_mut().bytes = white;
        harness.run_steps(2);
        harness.audit_shot("image-view-ring");
        harness.state_mut().state.zoom = 8.0;
        harness.run_steps(2);
        harness.audit_shot("image-view-ring-zoomed");
    }

    struct MatchCheckRoot {
        map: sqyre_domain::MatchMap,
        hits: Vec<sqyre_ports::Hit>,
        underlay: sqyre_ports::ImageBuf,
        zoom: crate::ImageViewState,
        state: crate::MatchCheckState,
    }

    impl View for MatchCheckRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            crate::MatchCheckView {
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
            }
            .show(cx);
        }
    }

    #[test]
    fn match_check_preview_shows_legend_and_hover() {
        let mut scores = vec![0.1f32; 64];
        scores[3 * 8 + 3] = 0.99;
        let mut harness = Harness::new(TestApp::new(MatchCheckRoot {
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
        }));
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
        harness.audit_shot("match-check");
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

    struct SearchAreaRoot {
        area: sqyre_domain::SearchArea,
        monitor_size: (u32, u32),
    }

    impl View for SearchAreaRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            crate::SearchAreaEditor {
                area: &mut self.area,
                monitor_size: self.monitor_size,
                scale: 1.0,
                image: None,
            }
            .show(cx);
        }
    }

    /// The editor of an area on a monitor of `monitor_size`, and where
    /// its canvas is.
    fn area_harness(
        (left, top, right, bottom): (i64, i64, i64, i64),
        monitor_size: (u32, u32),
    ) -> (Harness<TestApp<SearchAreaRoot>>, [f32; 4]) {
        use sqyre_domain::ScalarValue;
        let mut harness = Harness::new(TestApp::new(SearchAreaRoot {
            area: sqyre_domain::SearchArea {
                left_x: ScalarValue::Int(left),
                top_y: ScalarValue::Int(top),
                right_x: ScalarValue::Int(right),
                bottom_y: ScalarValue::Int(bottom),
                ..Default::default()
            },
            monitor_size,
        }));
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

    /// The outlines drawn in the accent colour once a blinking one shows.
    fn outlines_when_lit<A: App>(harness: &mut Harness<A>) -> Vec<egui::epaint::RectShape> {
        // One blink is four steps.
        let mut step = || {
            harness.run_steps(1);
            accent_outlines(harness)
        };
        let most = (0..4).map(|_| step().len()).max().unwrap_or_default();
        let mut lit = (0..4).map(|_| step());
        let lit = lit.find(|outlines| outlines.len() == most);
        lit.expect("it comes back")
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
        harness.state_mut().cx.set_monitor_looks(looks);
        harness.run_steps(2);
        let canvas = harness.label_rect("Search area").expect("canvas renders");
        // A quarter of 400 on either side, and at least 320 down.
        let shown = (600, 320);
        let at = |x: i32, y: i32| canvas_point(canvas, shown, x - 700, y - 340);
        let outline = |harness: &mut Harness<TestApp<SearchAreaRoot>>| {
            let outlines = outlines_when_lit(harness);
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
        near(outline(&mut harness), start);
        harness.audit_shot("search-area-close-up");

        let event = |harness: &mut Harness<TestApp<SearchAreaRoot>>, event: egui::Event| {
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
        near(outline(&mut harness), moved);
        event(&mut harness, press(false, to));
        harness.run_steps(1);
        near(outline(&mut harness), start);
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
        harness.audit_shot("search-area-editor");
    }

    struct PointRoot {
        point: sqyre_domain::Point,
        monitor_size: (u32, u32),
    }

    impl View for PointRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            crate::PointEditor {
                point: &mut self.point,
                monitor_size: self.monitor_size,
                scale: 1.0,
            }
            .show(cx);
        }
    }

    /// The editor of the point `(x, y)` on a monitor of
    /// `monitor_size`, and where its canvas is.
    fn point_harness(
        (x, y): (i64, i64),
        monitor_size: (u32, u32),
    ) -> (Harness<TestApp<PointRoot>>, [f32; 4]) {
        use sqyre_domain::ScalarValue;
        let mut app = TestApp::new(PointRoot {
            point: sqyre_domain::Point {
                x: ScalarValue::Int(x),
                y: ScalarValue::Int(y),
                ..Default::default()
            },
            monitor_size,
        });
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

    /// The middle of the refresh button, which lies over the top right
    /// corner of the preview `canvas`.
    fn refresh_over<A: App>(harness: &Harness<A>, canvas: [f32; 4]) -> egui::Pos2 {
        let [left, top, right, bottom] = harness
            .label_rect("Look at the screen again")
            .expect("the refresh button");
        let [canvas_left, canvas_top, canvas_right, canvas_bottom] = canvas;
        assert!(left > (canvas_left + canvas_right) / 2.0, "at the right");
        assert!(right <= canvas_right, "inside the picture");
        assert!(top >= canvas_top, "inside the picture");
        assert!(bottom < (canvas_top + canvas_bottom) / 2.0, "at the top");
        egui::pos2((left + right) / 2.0, (top + bottom) / 2.0)
    }

    /// Whether a box is filled or framed where the refresh button is.
    fn refresh_has_chrome<A: App>(harness: &Harness<A>) -> bool {
        let [left, top, right, bottom] = harness
            .label_rect("Look at the screen again")
            .expect("the refresh button");
        let button = egui::Rect::from_min_max(egui::pos2(left, top), egui::pos2(right, bottom));
        let shapes = harness.inner.output().shapes.iter();
        shapes
            .filter_map(|clipped| match &clipped.shape {
                egui::Shape::Rect(rect) => Some(rect.rect),
                _ => None,
            })
            .any(|rect| button.expand(2.0).contains_rect(rect))
    }

    /// The refresh button takes the pointer from the canvas under it: a
    /// click looks again and a drag does nothing (`layout.md`).
    #[test]
    fn the_refresh_button_lies_over_the_preview_and_takes_the_pointer() {
        let first = sqyre_domain::MonitorSlot::FIRST;
        let looked = Intent::Look(first);
        // The area covers the corner the button is in.
        let (mut harness, canvas) = area_harness((20, 0, 200, 90), (200, 100));
        let looks = vec![(first, patterned_look((200, 100)))];
        harness.state_mut().cx.set_monitor_looks(looks);
        harness.run_steps(2);
        let area = harness.state().area.clone();
        let button = refresh_over(&harness, canvas);
        assert!(!refresh_has_chrome(&harness), "bare at rest");
        harness.hover_label("Look at the screen again");
        harness.run_steps(2);
        assert!(!refresh_has_chrome(&harness), "bare when hovered");
        harness.audit_shot("refresh-overlay-hovered");
        pointer_drag(&mut harness, button, button);
        assert!(harness.state().intents.contains(&looked));
        pointer_drag(&mut harness, button, button + egui::vec2(-60.0, 20.0));
        assert_eq!(harness.state().area, area, "nothing moved");

        let (mut harness, canvas) = point_harness((10, 10), (200, 100));
        let button = refresh_over(&harness, canvas);
        pointer_drag(&mut harness, button, button);
        assert!(harness.state().intents.contains(&looked));
        pointer_drag(&mut harness, button, button + egui::vec2(-60.0, 20.0));
        let point = &harness.state().point;
        assert_eq!(point.x, sqyre_domain::ScalarValue::Int(10), "not placed");
        harness.audit_shot("refresh-overlay-point");
    }

    /// What names a place, each in its own kind of widget.
    struct PlacesRoot {
        options: Vec<crate::RefOption>,
        rows: Vec<crate::widgets::tree::TreeRow>,
        action: sqyre_domain::ActionKind,
    }

    impl View for PlacesRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let (ui, mut rest) = cx.split();
            for option in &self.options {
                crate::widgets::combo::option_row(ui, &mut rest, option, false);
            }
            cx.row_text("Member", 0, self.options[0].place.as_ref());
            cx.form(&mut self.action);
            cx.tree_view(&self.rows, false, &[], &Default::default(), None);
        }
    }

    /// Game's point Spot and its search areas Zone and Shot, Shot with a
    /// saved image, on a 1920×1080 monitor.
    fn place_geometries() -> crate::CoordGeometries {
        use sqyre_domain::{kind, EntityName, MonitorSlot};
        let mut geometries = crate::CoordGeometries::new();
        let program = EntityName::<kind::Program>::new("Game");
        let monitor_size = (1920, 1080);
        geometries.insert_point(
            &program,
            &EntityName::<kind::Point>::new("Spot"),
            crate::PointGeometry {
                on: crate::RecordedOn {
                    monitor: MonitorSlot::FIRST,
                    monitor_size,
                    scale: 1.0,
                },
                point: (1000, 500),
            },
        );
        for (name, image) in [("Zone", None), ("Shot", Some(&ONE_PIXEL_PNG[..]))] {
            geometries.insert_area(
                &program,
                &EntityName::<kind::SearchArea>::new(name),
                crate::AreaGeometry {
                    on: crate::RecordedOn {
                        monitor: MonitorSlot::FIRST,
                        monitor_size,
                        scale: 1.0,
                    },
                    rect: (800, 400, 1200, 600),
                    grid: (2, 4),
                    image: image.map(std::sync::Arc::from),
                },
            );
        }
        geometries
    }

    /// Game's point Spot, its search area Zone, its pictured area Shot and
    /// some of Zone's cells, on a 1920×1080 monitor.
    fn places_harness() -> Harness<TestApp<PlacesRoot>> {
        use sqyre_domain::{ActionKind, ActionType, CoordRef, ProgramEntityKind};
        let (area, point) = (ProgramEntityKind::SearchArea, ProgramEntityKind::Point);
        let named = |kind, wire: &str| {
            crate::RefOption::new(wire, wire).with_place(crate::PlaceRef::parse(kind, wire))
        };
        let options = vec![
            named(point, "Game~Spot"),
            named(area, "Game~Zone"),
            named(area, "Game~Shot"),
            named(area, "Game~Zone@1,1-1,2"),
            named(area, "Game~Gone"),
            named(area, "{where}"),
        ];
        let mut rows = tree_app().view.rows;
        let line = |name: &str, value: &str| (name.to_string(), value.to_string());
        rows[1].category = Some(ActionType::Move.meta().category);
        rows[1].tip = Some(crate::RowTip {
            title: "Mouse Move".to_string(),
            sections: vec![
                crate::TipSection {
                    title: "",
                    lines: vec![line("Point", "Game~Spot")],
                },
                crate::TipSection {
                    title: "Smoothing",
                    lines: vec![line("Smooth", "Smooth"), line("Longer name", "{low}")],
                },
            ],
        });
        rows[1].places = vec![
            options[0].place.clone().expect("a point"),
            options[1].place.clone().expect("an area"),
        ];
        let mut action = ActionKind::blank(ActionType::Move);
        if let ActionKind::Move(moved) = &mut action {
            moved.point = CoordRef::parse("Game~Spot");
        }
        let mut app = TestApp::new(PlacesRoot {
            options,
            rows,
            action,
        });
        let geometries = place_geometries();
        app.cx.set_library(crate::view::LibraryCx {
            geometries,
            ..Default::default()
        });
        let mut harness = Harness::with_size(app, [900.0, 800.0]);
        harness.run_steps(2);
        harness
    }

    /// Rows of the places in [`place_geometries`], and of one not known.
    struct PlaceRowsRoot;

    impl View for PlaceRowsRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            use sqyre_domain::{EntityKind, ProgramEntityKind};
            let rows = [
                (ProgramEntityKind::Point, "Game~Spot", "Spot"),
                (ProgramEntityKind::SearchArea, "Game~Zone", "Zone"),
                (ProgramEntityKind::SearchArea, "Game~Gone", "Gone"),
            ];
            for (kind, wire, label) in rows {
                let place = crate::PlaceRef::parse(kind, wire);
                let picture = crate::RowPicture {
                    place: place.as_ref(),
                    ..Default::default()
                };
                let path = Path::root().child(crate::Segment::Field(label));
                cx.menu_row(&path, label, false, EntityKind::Of(kind), picture);
            }
        }
    }

    /// A point's or a search area's row leads with a small picture of its
    /// monitor with the place marked, an area boxed; a place that is not
    /// known leads with nothing (lists.md).
    #[test]
    fn a_places_row_leads_with_a_picture_of_it() {
        let mut app = TestApp::new(PlaceRowsRoot);
        app.cx.set_library(crate::view::LibraryCx {
            geometries: place_geometries(),
            ..Default::default()
        });
        let mut harness = Harness::with_size(app, [900.0, 800.0]);
        harness.run_steps(2);
        let width = |label: &str| {
            let rect = harness.label_rect(label).expect("the row shows");
            rect[2] - rect[0]
        };
        let side = sqyre_theme::Size::Icon.points();
        assert!(
            width("Spot") > width("Gone") + side / 2.0,
            "the point's picture"
        );
        assert!(
            width("Zone") > width("Gone") + side / 2.0,
            "the area's picture"
        );
        let boxes = accent_outlines(&harness);
        assert_eq!(boxes.len(), 1, "the area boxed: {boxes:?}");
        let zone = harness.label_rect("Zone").expect("the row shows");
        let zone =
            egui::Rect::from_min_max(egui::pos2(zone[0], zone[1]), egui::pos2(zone[2], zone[3]));
        assert!(zone.contains_rect(boxes[0].rect), "inside Zone's row");
        harness.audit_shot("place-rows");
    }

    /// How many boxes the tooltip draws in the accent colour when its
    /// blinking one shows, which it does afterwards.
    fn pictured_boxes(harness: &mut Harness<TestApp<PlacesRoot>>, row: &str) -> usize {
        outlines_when_lit(harness);
        boxes_now(harness, row)
    }

    /// How many boxes the tooltip draws in the accent colour now: all but
    /// the hovered row's own.
    fn boxes_now(harness: &Harness<TestApp<PlacesRoot>>, row: &str) -> usize {
        let [left, top, right, bottom] = harness.label_rect(row).expect("the row shows");
        let row = egui::Rect::from_min_max(egui::pos2(left, top), egui::pos2(right, bottom));
        let boxes = accent_outlines(harness).into_iter();
        boxes
            .filter(|outline| !outline.rect.contains(row.center()))
            .count()
    }

    /// Whatever names a point or a search area pictures it in its tooltip
    /// (lists.md): over the last look at its monitor, which is asked for,
    /// or as its saved image, which needs none.
    #[test]
    fn whatever_names_a_place_pictures_it_in_its_tooltip() {
        let first = sqyre_domain::MonitorSlot::FIRST;
        let look = Intent::Look(first);
        let mut harness = places_harness();
        harness.hover_label("Game~Shot");
        harness.run();
        assert!(harness.has_label("1×1 px"), "its saved image");
        assert_eq!(
            pictured_boxes(&mut harness, "Game~Shot"),
            0,
            "and only that"
        );
        for nowhere in ["Game~Gone", "{where}"] {
            harness.hover_label(nowhere);
            harness.run();
            assert!(!harness.has_label_contains(" px"), "{nowhere} is nowhere");
        }
        assert!(!harness.state().intents.contains(&look), "none needed yet");

        harness.hover_label("Game~Zone");
        harness.run();
        assert!(
            harness.state().intents.contains(&look),
            "looks at its monitor"
        );
        let looks = vec![(first, patterned_look((1920, 1080)))];
        harness.state_mut().cx.set_monitor_looks(looks);
        harness.run_steps(2);
        assert!(harness.has_label("400×200 px"));
        assert_eq!(pictured_boxes(&mut harness, "Game~Zone"), 1, "the area");
        harness.audit_shot("area-tooltip");
        harness.hover_label("Game~Zone@1,1-1,2");
        harness.run();
        let boxes = pictured_boxes(&mut harness, "Game~Zone@1,1-1,2");
        assert_eq!(boxes, 3, "the area and two cells");

        for spot in ["Game~Spot", "Member", "Point"] {
            harness.hover_label("Game~Gone");
            harness.run();
            assert!(!harness.has_label("1000, 500"), "gone before {spot}");
            // The field's icon and its box share the field's name.
            let widest = |a: &[f32; 4], b: &[f32; 4]| (a[2] - a[0]).total_cmp(&(b[2] - b[0]));
            let rects = harness.label_rects(spot).into_iter();
            let rect = rects.max_by(widest).expect("it shows");
            let centre = egui::pos2((rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0);
            let moved = egui::Event::PointerMoved(centre);
            harness.inner.input_mut().events.push(moved);
            harness.run();
            assert!(harness.has_label("1000, 500"), "{spot}");
        }
        // The last was a field's box, which says what it is as well.
        assert_eq!(
            label_node_count(&harness, "Point\n\nWhere the mouse goes."),
            1
        );
        harness.audit_shot("point-tooltip");

        harness.hover_label("Wait");
        harness.run();
        assert!(harness.has_label("Mouse Move"), "the action's tooltip");
        assert!(!harness.has_label("1000, 500") && !harness.has_label("400×200 px"));
        assert_eq!(pictured_boxes(&mut harness, "Wait"), 1, "the area");
        harness.audit_shot("action-places-tooltip");
    }

    /// Each kind of widget that names a place tells the app while the
    /// pointer is on it, an action all of its own, and the list row leaves
    /// it to the app (desktop-marks.md).
    #[test]
    fn whatever_names_a_place_tells_it_while_pointed_at() {
        use sqyre_domain::ProgramEntityKind::{Point, SearchArea};
        let spot = || crate::PlaceRef::parse(Point, "Game~Spot").expect("a place");
        let zone = || crate::PlaceRef::parse(SearchArea, "Game~Zone").expect("a place");
        let mut harness = places_harness();
        let mut told = |label: &str| {
            // The field's icon and its box share the field's name.
            if label == "Point" {
                harness.hover_largest_label_containing(label);
            } else {
                harness.hover_label(label);
            }
            harness.run_steps(2);
            harness.state_mut().intents.clear();
            harness.run_steps(1);
            let intents = harness.state().intents.iter();
            let places = intents.filter_map(|intent| match intent {
                Intent::Preview(place) => Some(place.clone()),
                _ => None,
            });
            places.collect::<Vec<_>>()
        };
        assert_eq!(told("Game~Zone"), [zone()], "an option");
        assert_eq!(told("Member"), [spot()], "a label");
        assert_eq!(told("Point"), [spot()], "a field's box");
        assert_eq!(told("Wait"), [spot(), zone()], "an action");
        assert_eq!(told("Smooth"), [], "what names none");

        let mut rows = Harness::with_size(TestApp::new(PlaceRowsRoot), [900.0, 800.0]);
        rows.hover_label("Spot");
        rows.run_steps(2);
        assert!(rows.state().intents.is_empty());
    }

    /// The box around a place goes out and comes back, in a tooltip as in
    /// its form, and shows when either opens (data-editor-forms.md).
    #[test]
    fn a_places_marker_blinks_from_when_it_shows() {
        let mut places = places_harness();
        places.hover_label("Game~Zone");
        places.run();
        let (mut form, _) = area_harness((800, 400, 1200, 600), (1920, 1080));
        assert_eq!(accent_outlines(&form).len(), 1, "it opens showing");
        // A step is a quarter of a second, and it blinks once a second.
        let (mut tip, mut canvas) = (Vec::new(), Vec::new());
        for _ in 0..8 {
            places.run_steps(1);
            form.run_steps(1);
            tip.push(boxes_now(&places, "Game~Zone"));
            canvas.push(accent_outlines(&form).len());
        }
        for shown in [&tip, &canvas] {
            assert_eq!(shown.iter().sum::<usize>(), 4, "half the time: {shown:?}");
            assert_eq!(shown[..4], shown[4..], "every second");
        }
        // Away for a while, then back.
        places.hover_label("Game~Gone");
        places.run_steps(3);
        places.hover_label("Game~Zone");
        let opened = (0..8).find_map(|_| {
            places.run_steps(1);
            let open = places.has_label("400×200 px");
            open.then(|| boxes_now(&places, "Game~Zone"))
        });
        assert_eq!(opened, Some(1), "it opens showing again");
    }

    /// The app hears since when the marker that came last has blinked, for
    /// the outline on the desktop to blink with it (desktop-marks.md).
    #[test]
    fn the_app_hears_since_when_the_newest_marker_blinks() {
        let mut places = places_harness();
        let since = |harness: &Harness<TestApp<PlacesRoot>>| harness.state().cx.take_marker_since();
        assert_eq!(since(&places), None, "nothing is pictured");
        places.hover_label("Game~Zone");
        places.run();
        let zone = since(&places).expect("its tooltip shows");
        // Through an on and an off half.
        for _ in 0..5 {
            places.run_steps(1);
            assert_eq!(since(&places), Some(zone), "one blink");
        }
        places.hover_label("Game~Zone@1,1-1,2");
        places.run();
        assert!(since(&places).expect("another tooltip shows") > zone);

        let (form, _) = area_harness((800, 400, 1200, 600), (1920, 1080));
        assert!(form.state().cx.take_marker_since().is_some(), "a form's");
    }

    /// A look that failed says why under the place, drawn without a screen.
    #[test]
    fn a_place_tooltip_says_why_there_is_no_screen() {
        let mut harness = places_harness();
        let failed = crate::MonitorLook {
            picture: None,
            error: Some("monitor 1 is not connected".into()),
        };
        let looks = vec![(sqyre_domain::MonitorSlot::FIRST, failed)];
        harness.state_mut().cx.set_monitor_looks(looks);
        harness.hover_label("Game~Zone");
        harness.run();
        assert_eq!(pictured_boxes(&mut harness, "Game~Zone"), 1);
        assert!(harness.has_label("monitor 1 is not connected"));
    }

    /// Monitor lists the connected monitors with their sizes; a saved one
    /// that is not connected stays and says so (data-editor-forms.md).
    #[test]
    fn a_monitor_is_chosen_among_the_connected_ones() {
        use sqyre_domain::MonitorSlot;
        use sqyre_ports::test_support::FixedMonitors;
        use sqyre_ports::{DesktopRect, MonitorLayout as _};
        let slot = |n| MonitorSlot::new(std::num::NonZeroU32::new(n).expect("from 1"));
        let (mut harness, _) = point_harness((1000, 500), (1920, 1080));
        let monitors = FixedMonitors::new(vec![
            DesktopRect::new(0, 0, 1920, 1080),
            DesktopRect::new(1920, 0, 2560, 1440),
        ]);
        harness.state_mut().view.point.monitor = slot(3);
        harness.run_steps(1);
        assert!(harness.draws_text("Monitor 3"), "none known yet");
        harness.state_mut().cx.set_monitors(monitors.monitors());
        harness.run_steps(1);
        assert!(harness.draws_text("Monitor 3 (not connected)"));
        let open = |harness: &mut Harness<TestApp<PointRoot>>| {
            harness
                .inner
                .get_by_role_and_label(egui::accesskit::Role::ComboBox, "Monitor")
                .click();
            harness.run_steps(2);
        };
        open(&mut harness);
        harness.audit_shot("monitor-list");
        assert!(harness.has_label("Monitor 1 (1920×1080)"));
        harness.click_label("Monitor 2 (2560×1440)");
        harness.run_steps(2);
        assert_eq!(harness.state().view.point.monitor, slot(2));
        assert!(harness.draws_text("Monitor 2 (2560×1440)"));
    }

    /// A point is shown close up over the screen, and a place clicked
    /// there is the pixel seen under the pointer (data-editor-forms.md).
    #[test]
    fn a_point_is_placed_on_the_screen_shown_close_up() {
        use sqyre_domain::ScalarValue;
        let (mut harness, rect) = point_harness((1000, 500), (1920, 1080));
        harness.audit_shot("point-close-up");
        let screens = |harness: &Harness<TestApp<PointRoot>>| {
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
        let mut app = form_app(kind_value);
        let mut geometries = crate::CoordGeometries::new();
        geometries.insert_area(
            &EntityName::<kind::Program>::new("Game"),
            &EntityName::<kind::SearchArea>::new("Grid"),
            crate::AreaGeometry {
                on: crate::RecordedOn {
                    monitor: sqyre_domain::MonitorSlot::FIRST,
                    monitor_size: (200, 100),
                    scale: 1.0,
                },
                rect: (0, 0, 80, 60),
                grid: (3, 4),
                image: None,
            },
        );
        app.cx.set_library(crate::view::LibraryCx {
            geometries,
            ..Default::default()
        });
        let mut harness = Harness::new(app);
        harness.run_steps(2);
        harness.click_label("Choose cells");
        harness.run_steps(2);
        // The canvas carries its own accessible name, distinct
        // from the field's label and its button.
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
        harness.audit_shot("cells-canvas");
    }

    /// A ForEachCell form over Game~Grid (3x4 at 200x100) with the
    /// given cells selected (`None` = the whole area), with the
    /// popup of its cells open, and the canvas in it.
    fn cells_harness(
        initial: Option<sqyre_domain::CellSelection>,
    ) -> (
        Harness<TestApp<FormRoot<sqyre_domain::ActionKind>>>,
        [f32; 4],
    ) {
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
        let mut app = form_app(kind_value);
        let mut geometries = crate::CoordGeometries::new();
        geometries.insert_area(
            &EntityName::<kind::Program>::new("Game"),
            &EntityName::<kind::SearchArea>::new("Grid"),
            crate::AreaGeometry {
                on: crate::RecordedOn {
                    monitor: sqyre_domain::MonitorSlot::FIRST,
                    monitor_size: (200, 100),
                    scale: 1.0,
                },
                rect: (0, 0, 80, 60),
                grid: (3, 4),
                image: None,
            },
        );
        let icon = std::sync::Arc::from(&ONE_PIXEL_PNG[..]);
        app.cx.set_library(crate::view::LibraryCx {
            program_icons: [(sqyre_domain::NameKey::of("Game"), icon)].into(),
            geometries,
            ..Default::default()
        });
        let mut harness = Harness::new(app);
        harness.run_steps(2);
        harness.click_label("Choose cells");
        harness.run_steps(2);
        let canvas = harness.label_rect("Cell selection canvas");
        (harness, canvas.expect("the popup has the canvas"))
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
        harness: &Harness<TestApp<FormRoot<sqyre_domain::ActionKind>>>,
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
        let (mut harness, rect) = cells_harness(Some(CellSelection::from_range(1, 1, 1, 10)));
        let at = |x: i32, y: i32| canvas_point(rect, (200, 100), x, y);
        let area = egui::Rect::from_two_pos(at(0, 0), at(80, 60)).expand(0.5);
        let outlines = outlines_when_lit(&mut harness);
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

    fn chosen_cells(
        harness: &Harness<TestApp<FormRoot<sqyre_domain::ActionKind>>>,
    ) -> Option<sqyre_domain::CellSelection> {
        Some(selected_cells(harness)).filter(|cells| !cells.is_empty())
    }

    /// The button that leads a search area's field opens its cells in a
    /// popup, which changes nothing by itself: the whole area stays until a
    /// cell or every cell is chosen, and comes back by its button or with
    /// the last cell (data-editor-forms.md).
    #[test]
    fn the_cells_popup_chooses_cells_and_the_whole_area() {
        use sqyre_domain::CellSelection;
        let (mut harness, rect) = cells_harness(None);
        harness.audit_shot("cells-popup-whole");
        assert_eq!(chosen_cells(&harness), None, "opening it changes nothing");
        let at = canvas_point(rect, (200, 100), 50, 30);
        cell_pointer_drag(&mut harness, &[at], egui::PointerButton::Primary);
        let one = CellSelection::from_range(2, 3, 2, 3);
        assert_eq!(chosen_cells(&harness), Some(one), "only the clicked cell");
        harness.run_steps(2);
        harness.audit_shot("cells-popup-chosen");
        cell_pointer_drag(&mut harness, &[at], egui::PointerButton::Secondary);
        assert_eq!(chosen_cells(&harness), None, "none left is the whole area");

        harness.click_label("Every cell");
        harness.run_steps(2);
        let every = CellSelection::whole(3, 4);
        assert_eq!(chosen_cells(&harness), Some(every.clone()));
        harness.press_test_key(TestKey::Escape);
        harness.run_steps(2);
        assert!(!harness.has_label("Cell selection canvas"), "Esc closes it");
        assert_eq!(chosen_cells(&harness), Some(every), "and keeps the cells");

        harness.click_label("Choose cells");
        harness.run_steps(2);
        harness.click_label("Whole area");
        harness.run_steps(2);
        assert_eq!(chosen_cells(&harness), None);
    }

    /// The pin that picks cells on the desktop lies over the cells
    /// preview, left of its refresh button (`layout.md`).
    #[cfg(not(target_os = "android"))]
    #[test]
    fn the_cells_pin_lies_over_the_preview_left_of_refresh() {
        let (mut harness, canvas) = cells_harness(None);
        let pin = harness.label_rect("Pick cells on screen").expect("the pin");
        let again = harness
            .label_rect("Look at the screen again")
            .expect("refresh");
        assert_eq!(pin[2], again[0], "beside it");
        assert_eq!((pin[1], pin[3]), (again[1], again[3]));
        assert!(pin[0] >= canvas[0] && again[2] <= canvas[2] && pin[1] >= canvas[1]);
        let before = selected_cells(&harness);
        let at = egui::pos2((pin[0] + pin[2]) / 2.0, (pin[1] + pin[3]) / 2.0);
        pointer_drag(&mut harness, at, at);
        assert!(harness.state().intents.iter().any(|intent| {
            matches!(intent, Intent::Edited(path)
                if path.segments().last() == Some(&crate::Segment::Field("pick-cells")))
        }));
        assert_eq!(selected_cells(&harness), before, "no cell picked");
        harness.audit_shot("cells-pin-overlay");
    }

    #[test]
    fn tooltip_surface_shows_on_hover() {
        let mut harness = Harness::new(TestApp::new(TooltipRoot));
        harness.run();
        assert!(!harness.has_label("Tip text"), "no tip before hover");
        harness.inner.get_by_label("Hover me").hover();
        harness.run();
        assert!(
            harness.has_label("Tip text"),
            "hovering the anchor shows its tooltip"
        );
        harness.audit_shot("tooltip-surface");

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
            cx.bar(crate::path::Segment::Named("list"), &mut self.list);
            cx.side(crate::path::Segment::Named("form"), &mut self.form);
            cx.place(
                crate::intent::Room::Center,
                crate::path::Segment::Named("center"),
                &mut self.center,
            );
        }
    }

    struct LeafList(&'static str);

    impl crate::view::SideView for LeafList {
        fn strip(&self) -> crate::view::StripPicture {
            test_strip()
        }
    }

    impl View for LeafList {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let mut text = String::from("value");
            cx.name_edit(self.0, "", &mut text, false);
        }
    }

    #[test]
    fn right_panel_rows_are_not_clipped() {
        let mut harness = Harness::new(TestApp::new(RightPanelRoot {
            list: LeafList("Tags"),
            form: LeafList("Value"),
            center: LeafList("Text"),
        }));
        harness.run();
        assert!(harness.has_label("Value"));
        harness.audit_shot("right-panel");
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

    #[test]
    fn derived_places_show_panel_safely_in_any_declaration_order() {
        let mut harness = Harness::new(TestApp::new(OutOfOrderRoot {
            center: LeafList("Text"),
            form: LeafList("Value"),
            list: LeafList("Tags"),
        }));
        harness.run();
        let list = harness
            .label_rects("Tags")
            .first()
            .copied()
            .expect("left bar label");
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
        // Left panel hugs the left edge, the centre stands beside it,
        // the right panel sits at the right edge of the 960 harness.
        assert!(list[0] < 100.0, "left label at {list:?}");
        assert!(
            (19.0..100.0).contains(&centre[0]),
            "centre label at {centre:?}"
        );
        assert!(form[0] > 600.0, "right label at {form:?}");
    }

    #[test]
    fn harness_renders_and_intent_round_trips() {
        let mut harness = Harness::new(counter_app());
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

    #[derive(Default)]
    struct SlashRoot {
        name: String,
        query: String,
        sort: ListSort,
    }

    impl View for SlashRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.name_edit("Name", "", &mut self.name, false);
            cx.icon_button(crate::ActionIconSpec::Glyph(crate::glyph::PLUS), "Other");
            cx.search_row("things", &[], None, &mut self.query, &mut self.sort, None);
        }
    }

    /// A name's field that was never typed in takes an emoji at its end, also
    /// one of several characters, found by words of its name (`fields.md`).
    #[test]
    fn a_name_field_takes_an_emoji_picked_by_name() {
        let mut harness = Harness::new(TestApp::new(SlashRoot::default()));
        harness.state_mut().view.name = "Fika ".to_string();
        let font = crate::emoji::noto();
        harness.state_mut().cx.set_emoji_font(Some(font));
        harness.run_steps(2);
        harness.click_label("Add an emoji");
        harness.run_steps(4);
        harness.type_text("SWED flag");
        harness.run_steps(2);
        harness.click_label("flag: Sweden");
        harness.run_steps(3);
        assert_eq!(harness.state().view.name, "Fika 🇸🇪");
        assert!(harness.label_is_focused("Name"));
        assert!(!harness.has_label("flag: Sweden"), "it closed");
    }

    /// `/` focuses the search, unless another field holds focus
    /// (surfaces.md).
    #[test]
    fn slash_focuses_the_search_unless_a_field_holds_focus() {
        let mut harness = Harness::new(TestApp::new(SlashRoot::default()));
        harness.run_steps(2);
        assert!(!harness.label_is_focused("Search things"));
        harness.press_test_key(TestKey::Slash);
        harness.run_steps(2);
        assert!(
            harness.label_is_focused("Search things"),
            "`/` focused the search"
        );

        let mut harness = Harness::new(TestApp::new(SlashRoot::default()));
        harness.run_steps(2);
        harness.inner.get_by_label("Other").focus();
        harness.run_steps(1);
        harness.press_test_key(TestKey::Slash);
        harness.run_steps(2);
        assert!(
            harness.label_is_focused("Search things"),
            "a focused button takes no text"
        );

        let mut harness = Harness::new(TestApp::new(SlashRoot::default()));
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
    /// Advanced group.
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

    /// Advanced's title counts its shown fields that a new value has
    /// otherwise, as they are edited, and stays open meanwhile
    /// (layout.md).
    #[test]
    fn advanced_counts_the_fields_changed_from_a_new_value() {
        use sqyre_domain::{ActionKind, ActionType, OverlayButton, ShowWhenFound};

        let blank = ActionKind::blank(ActionType::ImageSearch);
        let mut harness = Harness::with_size(form_app(blank), [600.0, 1600.0]);
        harness.run_steps(2);
        assert!(harness.has_label("Advanced"), "a new action counts none");
        harness.open_advanced();
        harness.click_button_label("Increase Blur");
        harness.run_steps(2);
        assert!(harness.has_label("Advanced (1 changed)"));
        harness.click_button_label("Increase Match scale");
        harness.click_button_label("Increase Tolerance");
        harness.run_steps(2);
        assert!(
            harness.has_label("Advanced (1 changed)"),
            "the scale is at its most, and Tolerance is not in the group"
        );
        harness.click_button_label("Decrease Match scale");
        harness.run_steps(2);
        assert!(harness.has_label("Advanced (2 changed)"));
        assert!(harness.has_label("Decrease Blur"), "the group stays open");
        harness.click_button_label("Decrease Blur");
        harness.click_button_label("Increase Match scale");
        harness.run_steps(2);
        assert!(harness.has_label("Advanced"), "all are back");

        // A limit the wait mode does not use is not shown, so not counted.
        let mut kind = ActionKind::blank(ActionType::FindPixel);
        let ActionKind::FindPixel(find) = &mut kind else {
            unreachable!("a blank Find Pixel")
        };
        find.detection.wait.max_iterations = std::num::NonZeroU32::new(3);
        let mut harness = Harness::with_size(form_app(kind), [600.0, 1600.0]);
        harness.run_steps(2);
        assert!(harness.has_label("Advanced"), "an unused field");

        let button = OverlayButton {
            show_when_found: Some(ShowWhenFound {
                blur: 9,
                ..ShowWhenFound::default()
            }),
            ..OverlayButton::default()
        };
        let mut harness = Harness::with_size(form_app(button), [600.0, 1600.0]);
        harness.run_steps(2);
        assert!(harness.has_label("Advanced"), "the button's own");
        assert!(
            harness.has_label("Advanced (1 changed)"),
            "Show when found's"
        );
    }

    /// A form's section titles are larger than its fields' names and a
    /// group's title, with more room above them than between rows
    /// (layout.md).
    #[test]
    fn a_forms_section_titles_stand_out() {
        let mut harness = Harness::with_size(
            form_app(sqyre_domain::ImageSearch::default()),
            [400.0, 800.0],
        );
        harness.run_steps(3);
        let rect = |label: &str| harness.label_rects(label)[0];
        let gap = harness.text_box_rect("Tags")[1] - rect("Targets")[3];
        let above = rect("Targets")[1] - harness.text_box_rect("Name")[3];
        assert!(above > gap, "{above} above the title, {gap} under it");
        // A line runs on from each title to the form's edge.
        for title in ["Targets", "Area"] {
            let line = title_line(&harness, rect(title)).expect(title);
            assert!(line.max >= 399.0, "{title}: to {}", line.max);
        }
        let title = rect("Targets")[3] - rect("Targets")[1];
        let mut group = Harness::new(TestApp::new(HeadingRoot));
        group.run();
        let group = group.label_rects("Details")[0];
        // A group's title is in the size of the fields' names.
        assert!(title > group[3] - group[1], "{title} against {group:?}");
    }

    /// The rows of a form are light and dark in turn, on through its
    /// sections, whose titles are no rows, and a field with more under its
    /// box is one row (layout.md).
    #[test]
    fn a_forms_rows_are_striped_through_its_sections() {
        use sqyre_domain::ImageSearch;
        for width in [300.0, 960.0] {
            let search = ImageSearch {
                target_tags: vec!["+rare".into()],
                ..ImageSearch::default()
            };
            let mut harness = Harness::with_size(form_app(search), [width, 1200.0]);
            harness.run_steps(2);
            harness.open_advanced();
            harness.run_steps(2);
            let rows = [
                "Name",
                "Tags",
                "Items",
                "Tolerance",
                "Search area",
                "Wait mode",
                "Blur",
                "Match scale",
            ];
            let dark: Vec<bool> = (0..rows.len()).map(|row| row % 2 == 1).collect();
            assert_eq!(harness.on_stripes(&rows), dark, "at {width}");
            assert_eq!(harness.on_stripes(&["Targets", "Area"]), [false; 2]);
            let pill = harness.rects_containing("rare")[0];
            let field = harness.text_box_rect("Tags");
            let stripes = harness.stripes();
            let both = |stripe: &[f32; 4]| stripe[1] <= field[1] && pill[3] <= stripe[3];
            assert!(stripes.iter().any(both), "the tag is in its field's row");
            for stripe in stripes {
                assert!(stripe[0] <= 25.0, "from the form's left: {stripe:?}");
                assert!(stripe[2] >= width - 2.0, "to its right: {stripe:?}");
            }
        }
    }

    /// A picker's rows alternate as they show, sorted or searched, inside
    /// its popup (lists.md).
    #[test]
    fn a_pickers_rows_stay_striped_when_sorted_and_searched() {
        let mut harness = pickers();
        harness.click_label("Framed");
        harness.run_steps(3);
        let in_turn = [false, true, false];
        assert_eq!(harness.on_stripes(&["Barn", "Farm", "Field"]), in_turn);
        let popup = harness.surface_rect(egui::Order::Foreground);
        for stripe in harness.stripes() {
            let inside = popup.left() <= stripe[0] && stripe[2] <= popup.right();
            assert!(inside, "{stripe:?} in {popup:?}");
            assert!(stripe[2] - stripe[0] > popup.width() - 4.0, "{stripe:?}");
        }
        harness.click_label("Sort Framed: Own order");
        harness.run_steps(3);
        harness.click_label("Z to A");
        harness.run_steps(3);
        assert_eq!(harness.on_stripes(&["Field", "Farm", "Barn"]), in_turn);
        harness.type_text("f");
        harness.run_steps(3);
        assert_eq!(harness.on_stripes(&["Field", "Farm"]), in_turn[..2]);
    }

    /// ← closes and → opens the Advanced group whose header has the
    /// keyboard (lists.md).
    #[test]
    fn left_and_right_close_and_open_the_advanced_group() {
        use TestKey::{ArrowLeft, ArrowRight};
        let mut harness = Harness::new(form_app(AdvancedFixture::default()));
        harness.run_steps(2);
        harness.focus_label("Advanced");
        harness.run_steps(2);
        let presses = [
            (ArrowLeft, false),
            (ArrowRight, true),
            (ArrowRight, true),
            (ArrowLeft, false),
        ];
        for (key, open) in presses {
            harness.press_test_key(key);
            harness.run_steps(30);
            assert_eq!(label_node_count(&harness, "Knob") > 0, open);
            assert!(harness.label_is_focused("Advanced"));
        }
    }

    /// A click on a problem's mark opens the closed Advanced group its
    /// field is in (layout.md).
    #[test]
    fn going_to_a_problem_opens_the_advanced_group_it_is_in() {
        let app = form_app(AdvancedFixture::default());
        let knob = Path::root().child(crate::Segment::Field("knob"));
        app.cx.cue_problem(knob);
        let mut harness = Harness::new(app);
        harness.run_steps(30);
        assert!(label_node_count(&harness, "Knob") > 0);
    }

    /// Common fields come first; the rarely needed ones sit in one
    /// Advanced group, collapsed until opened, below them
    /// (layout.md).
    #[test]
    fn advanced_group_is_collapsed_until_opened_and_sits_last() {
        let mut harness = Harness::new(form_app(AdvancedFixture::default()));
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
        harness.open_advanced();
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

    /// The line that runs on from the section title at `title`: from where
    /// to where.
    fn title_line<A: App>(harness: &Harness<A>, title: [f32; 4]) -> Option<egui::Rangef> {
        let mut shapes = harness.inner.output().shapes.iter();
        shapes.find_map(|clipped| match &clipped.shape {
            egui::Shape::LineSegment { points: [a, b], .. } => {
                let beside = a.y == b.y && (title[1]..title[3]).contains(&a.y);
                (beside && a.x > title[2]).then(|| egui::Rangef::new(a.x, b.x))
            }
            _ => None,
        })
    }

    struct HeadingRoot;

    impl View for HeadingRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.section_heading("Attempts", Some(3), "Every try, in order", |cx| {
                if cx.icon_button(
                    crate::widgets::icon::ActionIconSpec::Glyph(crate::widgets::icon::glyph::PLUS),
                    "New attempt",
                ) {
                    cx.intent(Intent::Run(Path::root(), Command::New));
                }
            });
            cx.group_heading("Details");
        }
    }

    /// A section heading carries its count, its help tooltip and
    /// its actions at the row's right end; a group heading is a
    /// bold small title (layout.md).
    #[test]
    fn section_heading_shows_count_help_and_actions() {
        let mut harness = Harness::new(TestApp::new(HeadingRoot));
        harness.run();
        assert!(harness.has_label("Attempts"), "the section title shows");
        assert!(
            harness.has_label("3"),
            "its count shows in a bubble after it"
        );
        assert!(harness.has_label("Details"), "the group title shows");
        let title = harness.label_rects("Attempts")[0];
        let action = harness.label_rects("New attempt")[0];
        assert!(
            action[0] > title[2],
            "its actions sit at the right end of the title row ({action:?} vs {title:?})"
        );
        let line = title_line(&harness, title).expect("the title's line");
        let count = harness.label_rects("3")[0];
        assert!(count[2] < line.min && line.max <= action[0], "{line:?}");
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

    /// Fields with help and without, by name and by icon alone.
    struct FieldTipsRoot {
        by_icon: bool,
        on: bool,
    }

    impl View for FieldTipsRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            use crate::widgets::{
                self,
                icon::{glyph, ActionIconSpec},
            };
            let names = match self.by_icon {
                true => crate::FieldNames::IconOnly,
                false => cx.shared_names_of(&["Program", "Disabled"]),
            };
            // In a scroll area, as a form's panel is.
            let fields = |cx: &mut ShowCx<'_>| {
                cx.field_pair("Program", "Where it runs", |cx| {
                    let (ui, mut rest) = cx.split();
                    let clear = widgets::bare_icon_width(ui);
                    let none: &[crate::RefOption] = &[];
                    widgets::picker_frameless(ui, &mut rest, "Program", "Game", none, None, clear);
                    cx.icon_button(ActionIconSpec::Glyph(glyph::X), "Clear");
                });
                crate::walk::flag_edit(cx, "disabled", "Disabled", &mut self.on);
            };
            cx.scroll_vertical(|cx| cx.sharing(names, fields));
        }
    }

    /// All of a field's pair has the tooltip of its icon and name, its name
    /// and help or its name alone, once; a button in it that does something
    /// of its own keeps its own words (layout.md).
    #[test]
    fn a_fields_value_has_the_tooltip_of_its_icon() {
        use egui::accesskit::Role;
        for by_icon in [false, true] {
            let mut harness = Harness::new(TestApp::new(FieldTipsRoot { by_icon, on: false }));
            harness.run();
            let tip = "Program\n\nWhere it runs";
            let shown = |harness: &Harness<_>| label_node_count(harness, tip);
            assert_eq!(shown(&harness), 0, "before any hover");
            for role in [Role::ComboBox, Role::Label] {
                let nodes = harness.inner.query_all_by_role_and_label(role, "Program");
                nodes.last().expect("it shows").hover();
                harness.run();
                assert_eq!(shown(&harness), 1, "{role:?}, by icon: {by_icon}");
            }
            harness.hover_label("Clear");
            harness.run();
            assert_eq!(shown(&harness), 0, "Clear says its own words");
            assert_eq!(label_node_count(&harness, "Clear"), 1);

            // The room beside a tick is the field's too.
            let named = label_node_count(&harness, "Disabled");
            let tick = harness
                .inner
                .get_by_role_and_label(Role::CheckBox, "Disabled");
            let tick = tick.rect();
            let beside = tick.right_center() + egui::vec2(tick.width() * 2.0, 0.0);
            for at in [tick.center(), beside] {
                let moved = egui::Event::PointerMoved(at);
                harness.inner.input_mut().events.push(moved);
                harness.run();
                let shown = label_node_count(&harness, "Disabled");
                assert_eq!(shown, named + 1, "{at:?}, by icon: {by_icon}");
            }

            // A finger held on that room, and on a button.
            let clear = harness.label_rect("Clear").expect("the button");
            let clear = [(clear[0] + clear[2]) / 2.0, (clear[1] + clear[3]) / 2.0];
            harness.finger_down(beside.into(), 60);
            assert_eq!(label_node_count(&harness, "Disabled"), named + 1);
            harness.finger_lifts(beside.into());
            harness.finger_down(clear, 60);
            assert_eq!(shown(&harness), 0, "by icon: {by_icon}");
            assert_eq!(label_node_count(&harness, "Clear"), 1);
            harness.finger_lifts(clear);
        }
    }

    struct HintRoot {
        query: String,
    }

    impl View for HintRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            let (ui, Rest { theme, .. }) = cx.split();
            let mut sort = ListSort::default();
            crate::widgets::list::search_field(
                ui,
                theme,
                "things",
                &mut self.query,
                Some(&mut sort),
                None,
            );
        }
    }

    /// A text field with a hint has the hint as its accessible
    /// name, empty or typed (surfaces.md).
    #[test]
    fn a_hinted_field_is_named_by_its_hint() {
        let mut harness = Harness::new(TestApp::new(HintRoot {
            query: String::new(),
        }));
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
        let mut harness = Harness::new(counter_app());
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
        let mut harness = Harness::new(counter_app());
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

    struct DisabledButtonsRoot;

    impl View for DisabledButtonsRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            use crate::widgets::icon::{glyph, ActionIconSpec};
            let stop = ActionIconSpec::Glyph(glyph::STOP);
            cx.icon_button_enabled(stop.clone(), "Stop here", false, "Nothing runs");
            cx.ui().add_enabled_ui(false, |ui| {
                crate::widgets::icon_button_enabled(ui, &stop, "Halt", false, "All is off");
                crate::widgets::icon_button(ui, &ActionIconSpec::Grid, "Grid icon");
            });
        }
    }

    /// A disabled icon button's tooltip says why it is disabled, inside
    /// a disabled `Ui` too, where any other button's says its own words
    /// (surfaces.md).
    #[test]
    fn a_disabled_icon_buttons_tooltip_says_why() {
        let mut harness = Harness::new(TestApp::new(DisabledButtonsRoot));
        harness.run();
        assert!(!harness.has_label("Nothing runs"));
        harness.hover_label("Stop here");
        harness.run();
        assert!(harness.has_label("Nothing runs"));
        harness.hover_label("Halt");
        harness.run();
        assert!(harness.has_label("All is off"));
        assert!(!harness.has_label("Nothing runs"));
        let grid_before = label_node_count(&harness, "Grid icon");
        harness.hover_label("Grid icon");
        harness.run();
        assert_eq!(label_node_count(&harness, "Grid icon"), grid_before + 1);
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
                crate::widgets::icon::ActionIconSpec::Glyph(crate::widgets::icon::glyph::PLAY),
                "Farm",
                true,
            );
            cx.tab_button(
                crate::widgets::icon::ActionIconSpec::Glyph(crate::widgets::icon::glyph::STOP),
                "Mine",
                false,
            );
        }
    }

    /// A row Sqyre paints itself carries its kind's role, its
    /// label, and whether it is selected (surfaces.md).
    #[test]
    fn self_painted_row_names_its_kind_label_and_selection() {
        let mut harness = Harness::new(TestApp::new(SelectedRowRoot {
            farm: sqyre_domain::EntityId::new(),
            mine: sqyre_domain::EntityId::new(),
        }));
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
        let mut harness = Harness::with_size(form_app(value), [900.0, 1600.0]);
        harness.run_steps(3);
        harness.open_advanced();
        for key in "+Big Farm,+Big Farm, -raid night".chars() {
            harness.type_into_text_box(label, &key.to_string());
            harness.run_steps(2);
        }
        harness.press_test_key(TestKey::Escape);
        harness.run_steps(3);
        harness.audit_shot(&format!("tags-{label}"));
        let typed = spell(&harness.state().value);
        harness.click_label("Remove +Big Farm");
        harness.run_steps(2);
        [typed, spell(&harness.state().value)]
    }

    /// Every field that holds tags takes several, with spaces in
    /// them, and shows each as a pill that removes it (`fields.md`).
    #[test]
    fn every_tags_field_takes_several_tags_as_pills() {
        use sqyre_domain::{ImageSearch, Item, ItemSortBy, MacroMeta, TagName};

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
    }

    /// A tag filter's pill includes or excludes its tag: a click turns
    /// one into the other, its menu can remove it, and a tag typed again
    /// with the other sign changes its pill (`fields.md`).
    #[test]
    fn a_tag_filters_pill_flips_and_its_menu_removes_it() {
        let search = sqyre_domain::ImageSearch::default();
        let mut harness = Harness::with_size(form_app(search), [900.0, 1600.0]);
        harness.run_steps(3);
        let filters = |harness: &Harness<_>| -> Vec<String> {
            let app: &TestApp<FormRoot<sqyre_domain::ImageSearch>> = harness.state();
            let filters = app.value.target_tags.iter();
            filters.map(|filter| filter.as_str().to_string()).collect()
        };
        for key in "+Big Farm,-holy,-big farm,".chars() {
            harness.type_into_text_box("Tags", &key.to_string());
            harness.run_steps(2);
        }
        assert_eq!(filters(&harness), ["-big farm", "-holy"], "one pill a tag");
        harness.click_label("Excludes holy");
        harness.run_steps(2);
        assert_eq!(filters(&harness), ["-big farm", "+holy"], "a click flips");
        harness.secondary_click_label("Excludes big farm");
        harness.run_steps(2);
        harness.click_label("Remove");
        harness.run_steps(2);
        assert_eq!(filters(&harness), ["+holy"], "the menu removes");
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
        let mut harness = Harness::with_size(form_app(meta), [900.0, 500.0]);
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

    /// A key's picker records it, from the circle where another picker has
    /// its `+` (`fields.md`).
    #[test]
    fn a_key_is_recorded_from_its_picker() {
        use sqyre_domain::{Key, MacroMeta, Press, PressInput, PressState};

        fn record<T: sqyre_domain::Visit>(value: T, label: &str) {
            let mut harness = Harness::with_size(form_app(value), [500.0, 500.0]);
            harness.run_steps(3);
            let record = format!("Record {label}");
            assert!(!harness.has_label(&record), "{label}: none beside it");
            harness.open_picker(label);
            harness.audit_shot(&format!("picker-record-{label}"));
            let search = harness.text_box_rect(&format!("Search {label}"));
            let circle = harness.label_rect(&record).expect("in the picker");
            assert!(circle[0] >= search[2], "{label}: right of the search");
            harness.click_label(&record);
            harness.run_steps(3);
            assert!(!harness.has_label(&record), "{label}: it closed");
            let asked = harness.state().intents.iter().filter(|intent| {
                matches!(intent, Intent::Edited(path)
                    if path.segments().last() == Some(&crate::Segment::Field("record")))
            });
            assert_eq!(asked.count(), 1, "{label}: asked to record");
        }

        let hotkey = vec![Key::Ctrl, Key::Shift, Key::A];
        record(
            MacroMeta {
                hotkey,
                ..MacroMeta::default()
            },
            "Hotkey",
        );
        let press = Press::new(PressInput::Key(Key::A), PressState::Tap);
        record(press, "Key");
    }

    /// A colour is sampled off the screen from its picker, where that is
    /// offered (`fields.md`).
    #[test]
    fn a_colour_is_sampled_from_its_picker() {
        let find = sqyre_domain::FindPixel::default();
        let mut harness = Harness::with_size(form_app(find), [900.0, 900.0]);
        harness.run_steps(3);
        let sample = "Sample Target color on screen";
        assert!(!harness.has_label(sample), "none beside the field");
        harness.click_label("Pick Target color");
        harness.run_steps(4);
        harness.audit_shot("color-picker-dropper");
        harness.click_label(sample);
        harness.run_steps(3);
        assert!(!harness.has_label(sample), "the picker closed");
        let asked = harness.state().intents.iter().filter(|intent| {
            matches!(intent, Intent::Edited(path)
                if path.segments().last() == Some(&crate::Segment::Field("pick-screen")))
        });
        assert_eq!(asked.count(), 1, "asked to sample");

        let button = sqyre_domain::OverlayButton::default();
        let mut harness = Harness::with_size(form_app(button), [900.0, 1600.0]);
        harness.run_steps(3);
        harness.open_advanced();
        harness.click_label("Pick Border color");
        harness.run_steps(4);
        assert!(!harness.has_label_contains("Sample "), "no dropper there");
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
        let mut harness = Harness::with_size(form_app(meta), [900.0, 500.0]);
        harness.run_steps(3);
        harness.audit_shot("hotkey-keys");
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
            assert_row_controls_share_a_centre(form_app(kind));
        }
        let meta = MacroMeta {
            hotkey: chord,
            ..Default::default()
        };
        assert_row_controls_share_a_centre(form_app(meta));
    }

    fn share_a_centre(a: [f32; 4], b: [f32; 4]) -> bool {
        let a_centre = (a[1] + a[3]) / 2.0;
        let b_centre = (b[1] + b[3]) / 2.0;
        (a_centre - b_centre).abs() < 1.0
    }

    fn first_rect(
        harness: &Harness<TestApp<FormRoot<impl sqyre_domain::Visit + 'static>>>,
        label: &str,
    ) -> Option<[f32; 4]> {
        harness.label_rects(label).into_iter().next()
    }

    /// What a remove removes: the editor named `label`, or the
    /// key's text, whose name goes on with the key.
    fn named_rect(
        harness: &Harness<TestApp<FormRoot<impl sqyre_domain::Visit + 'static>>>,
        label: &str,
    ) -> Option<[f32; 4]> {
        first_rect(harness, label).or_else(|| {
            let keys = harness.rects_containing(&format!("{label}: "));
            keys.into_iter().next()
        })
    }

    fn assert_row_controls_share_a_centre<T: sqyre_domain::Visit + 'static>(
        app: TestApp<FormRoot<T>>,
    ) {
        let mut harness = Harness::with_size(app, [1100.0, 900.0]);
        harness.run_steps(3);
        harness.open_advanced();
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
