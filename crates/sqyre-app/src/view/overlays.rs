//! What shows over every page: logs, the palette, the chooser, the key
//! recorder and the prompts.

use crate::macros::capture::Review;
use crate::startup::IntroItem;
use sqyre_ui::{
    glyph, name_matches, ActionIconSpec, ClipboardPress, Command, ImageViewState, Intent, Path,
    Segment, ShowCx, View, ZoomPress,
};

use crate::view::macros::TreePopup;
use crate::view::PageKind;

/// The command palette's path: its `Open`/`Close` and its picks
/// (`Index` into the shown rows) and search (`Field("search")`).
pub fn palette_path() -> Path {
    Path::named("palette")
}

/// The hotkey chooser's path; a pick is its `Index` into the
/// chooser rows.
pub fn chooser_path() -> Path {
    Path::named("chooser")
}

/// The key recorder prompt's path; its Save/Cancel are its
/// `key-record-save` / `key-record-cancel` fields.
pub fn key_recorder_path() -> Path {
    Path::named("key-recorder")
}

/// The run Prompt's path (its Confirm/Close).
pub fn run_prompt_path() -> Path {
    Path::named("run-prompt")
}

/// The restore prompt's path.
pub fn restore_path() -> Path {
    Path::named("restore")
}

/// The rename-onto-a-taken-name prompt's path; its answers are
/// its `replace-overwrite` / `replace-clear` fields.
pub fn replace_path() -> Path {
    Path::named("replace")
}

/// A chooser row as derived: a chord-group header, or a macro
/// offered under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChooserRow {
    Header(String),
    Macro(String),
}

/// One option a run Prompt question offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptOptionRow {
    pub label: String,
    /// The answer text this option writes (`Program~Name`).
    pub wire: String,
    /// A search area's grid, for its cell pick.
    pub grid: Option<(i32, i32)>,
}

/// One run Prompt question as painted: its label, its variable,
/// its kind's picker over `options`.
pub struct PromptDisplayQuestion {
    pub label: String,
    pub variable: String,
    pub kind: sqyre_domain::PromptQuestionKind,
    pub options: Vec<PromptOptionRow>,
}

/// A prompt that asks between ways to go ahead: Enter picks the first,
/// Esc and Cancel none.
pub struct ChoicePromptView {
    path: Path,
    message: String,
    lines: Vec<String>,
    choices: [Choice; 2],
}

struct Choice {
    label: &'static str,
    icon: ActionIconSpec,
    /// The field its `Edited` intent names under the prompt's path.
    field: &'static str,
    /// Whether it saves; the others replace or drop something.
    saves: bool,
}

/// What the question about unsaved edits says (`fields.md`).
pub struct UnsavedPrompt {
    pub message: String,
    pub lines: Vec<String>,
}

impl ChoicePromptView {
    /// A rename onto a taken name (`entities.md`), with the references
    /// it changes.
    pub fn replace(message: &str, changes: &[String]) -> Self {
        let mut lines = Vec::new();
        if !changes.is_empty() {
            let mut text = "It also changes:".to_string();
            push_listed(&mut text, changes);
            lines.push(text);
        }
        Self {
            path: replace_path(),
            message: message.to_string(),
            lines,
            choices: [
                Choice {
                    label: "Overwrite",
                    icon: ActionIconSpec::Glyph(glyph::WARNING),
                    field: "replace-overwrite",
                    saves: false,
                },
                Choice {
                    label: "Clear",
                    icon: ActionIconSpec::Glyph(glyph::ERASER),
                    field: "replace-clear",
                    saves: false,
                },
            ],
        }
    }

    /// Restoring `archive` (`settings-preferences.md`, Backups).
    pub fn restore(archive: &std::path::Path) -> Self {
        Self {
            path: restore_path(),
            message: format!("Restore {}?", archive.display()),
            lines: vec![
                "Merge adds the backup to what you have; where both have something of one \
                 name, the backup's is kept."
                    .to_string(),
                "Replace all puts the backup in place of every macro, program and image."
                    .to_string(),
                "Both use the backup's settings. What is replaced stays in the data folder's \
                 trash for 30 days."
                    .to_string(),
            ],
            choices: [
                Choice {
                    label: "Merge",
                    icon: ActionIconSpec::Glyph(glyph::PLUS),
                    field: "restore-merge",
                    saves: false,
                },
                Choice {
                    label: "Replace all",
                    icon: ActionIconSpec::Glyph(glyph::WARNING),
                    field: "restore-overwrite",
                    saves: false,
                },
            ],
        }
    }

    /// Leaving, or losing, edits that are not saved.
    pub fn unsaved(prompt: UnsavedPrompt) -> Self {
        Self {
            path: unsaved_path(),
            message: prompt.message,
            lines: prompt.lines,
            choices: [
                Choice {
                    label: "Save",
                    icon: ActionIconSpec::Glyph(glyph::FLOPPY_DISK),
                    field: "unsaved-save",
                    saves: true,
                },
                Choice {
                    label: "Discard",
                    icon: ActionIconSpec::Glyph(glyph::TRASH),
                    field: "unsaved-discard",
                    saves: false,
                },
            ],
        }
    }

    /// Saving YAML over a macro that changed since it was opened.
    pub fn stale_yaml() -> Self {
        Self {
            path: stale_yaml_path(),
            message: "This macro changed after you began editing its YAML.".to_string(),
            lines: vec![
                "Overwrite saves your YAML over those changes.".to_string(),
                "Reload drops your YAML and shows the macro as it is now.".to_string(),
            ],
            choices: [
                Choice {
                    label: "Overwrite",
                    icon: ActionIconSpec::Glyph(glyph::WARNING),
                    field: "yaml-overwrite",
                    saves: false,
                },
                Choice {
                    label: "Reload",
                    icon: ActionIconSpec::Glyph(glyph::ARROW_CLOCKWISE),
                    field: "yaml-reload",
                    saves: false,
                },
            ],
        }
    }

    fn show_body(&self, cx: &mut ShowCx<'_>) {
        cx.text(&self.message);
        for line in &self.lines {
            cx.text(line);
        }
        let mut chosen = cx.take_enter().then_some(self.choices[0].field);
        cx.horizontal(|cx| {
            for choice in &self.choices {
                let icon = choice.icon.clone();
                let pressed = if choice.saves {
                    cx.save_button(icon, choice.label, true, "")
                } else {
                    let danger = sqyre_ui::ButtonKind::Danger;
                    cx.icon_button_kind(icon, choice.label, danger, true, "")
                };
                if pressed {
                    chosen = Some(choice.field);
                }
            }
            if cx.icon_button(ActionIconSpec::Glyph(glyph::X), "Cancel") {
                cx.intent(Intent::Close(self.path.clone()));
            }
        });
        if let Some(field) = chosen {
            cx.intent(Intent::Edited(self.path.child(Segment::Field(field))));
        }
    }
}

fn show_intro(cx: &mut ShowCx<'_>, items: &[IntroItem]) {
    cx.section_heading("Before you start", None, "", |_| {});
    cx.text("Sqyre needs these to run macros. Nothing is asked until you continue.");
    for item in items {
        cx.section_heading(item.title, None, "", |_| {});
        cx.text(item.why);
        if let Some(command) = item.command {
            cx.horizontal(|cx| {
                cx.text(command);
                if cx.icon_button(ActionIconSpec::Glyph(glyph::COPY), "Copy command") {
                    cx.copy_text(command);
                }
            });
        }
    }
    cx.text("Settings → Permissions shows them any time.");
    let clicked = cx.icon_button(ActionIconSpec::Glyph(glyph::CHECK), "Continue");
    if clicked || cx.take_enter() {
        cx.intent(Intent::Edited(
            Path::named("intro").child(Segment::Field("intro-done")),
        ));
    }
}

/// The run Prompt surface (waiting-actions.md): one section per
/// question, each painting its kind's picker over the catalog
/// options the app derived at ask time; Confirm only once every
/// question has a non-empty answer.
pub struct RunPromptView<'a> {
    pub message: String,
    pub questions: &'a [PromptDisplayQuestion],
    pub answers: &'a mut Vec<String>,
    pub cells: &'a mut Vec<sqyre_domain::CellSelection>,
    /// This prompt replaced the last while the surface stayed
    /// open: its first text answer takes the focus again
    /// (surfaces.md).
    pub fresh: bool,
}

impl RunPromptView<'_> {
    fn show_body(&mut self, cx: &mut ShowCx<'_>) {
        use sqyre_domain::PromptQuestionKind;
        let title = if self.message.trim().is_empty() {
            "Prompt".to_string()
        } else {
            self.message.clone()
        };
        cx.text(&title);
        let first_text = self
            .questions
            .iter()
            .position(|question| question.kind == PromptQuestionKind::Text);
        for (index, question) in self.questions.iter().enumerate() {
            let label = if question.label.trim().is_empty() {
                format!("Question {}", index + 1)
            } else {
                question.label.clone()
            };
            cx.scroll_vertical(|cx| {
                cx.text(&label);
                cx.text(&format!("→ {{{}}}", question.variable));
                let answer = &mut self.answers[index];
                match question.kind {
                    PromptQuestionKind::Text => {
                        let name = format!("Answer for {label}");
                        cx.focused_text_edit(
                            &name,
                            answer,
                            self.fresh && first_text == Some(index),
                        );
                    }
                    PromptQuestionKind::Point | PromptQuestionKind::Atlas => {
                        for option in &question.options {
                            if cx.selectable_row(&option.label, *answer == option.wire) {
                                *answer = option.wire.clone();
                                self.cells[index] = sqyre_domain::CellSelection::default();
                            }
                        }
                    }
                    PromptQuestionKind::SearchArea => {
                        let mut picked: Option<&PromptOptionRow> = None;
                        for option in &question.options {
                            let base = answer
                                .split_once('@')
                                .map_or(answer.as_str(), |(base, _)| base);
                            if cx.selectable_row(&option.label, base == option.wire) {
                                picked = Some(option);
                            }
                        }
                        if let Some(option) = picked {
                            *answer = option.wire.clone();
                            self.cells[index] = sqyre_domain::CellSelection::default();
                        }
                        let base_wire = answer
                            .split_once('@')
                            .map_or(answer.as_str(), |(base, _)| base)
                            .to_string();
                        if let Some(option) = question.options.iter().find(|o| o.wire == base_wire)
                        {
                            if let Some((rows, cols)) = option.grid {
                                for r in 1..=rows {
                                    for c in 1..=cols {
                                        let cell_label = format!("Cell {r},{c}");
                                        let selected = self.cells[index].contains(r, c);
                                        if cx.selectable_row(&cell_label, selected) {
                                            if selected {
                                                self.cells[index].remove(r, c);
                                            } else {
                                                self.cells[index].insert(r, c);
                                            }
                                            *answer = if self.cells[index].is_empty() {
                                                option.wire.clone()
                                            } else {
                                                format!(
                                                    "{}@{}",
                                                    option.wire,
                                                    self.cells[index].encode_suffix()
                                                )
                                            };
                                        }
                                    }
                                }
                            }
                        }
                    }
                    PromptQuestionKind::Item => {
                        for option in &question.options {
                            let selected = answer.lines().any(|line| line == option.wire);
                            if cx.selectable_row(&option.label, selected) {
                                let joined = {
                                    let mut lines: Vec<&str> = answer
                                        .lines()
                                        .filter(|line| *line != option.wire)
                                        .collect();
                                    if !selected {
                                        lines.push(&option.wire);
                                    }
                                    lines.join("\n")
                                };
                                *answer = joined;
                            }
                        }
                    }
                }
            });
        }
        let ready = self.answers.len() == self.questions.len()
            && self.answers.iter().all(|answer| !answer.trim().is_empty());
        // Enter confirms once every answer stands, while no
        // widget in the prompt holds the keyboard (surfaces.md).
        if ready && cx.take_enter() {
            cx.intent(Intent::Confirm(run_prompt_path()));
        }
        cx.horizontal(|cx| {
            if cx.icon_button_enabled(
                ActionIconSpec::Glyph(glyph::CHECK),
                "Confirm",
                ready,
                "Answer every question first",
            ) {
                cx.intent(Intent::Confirm(run_prompt_path()));
            }
            if cx.icon_button(ActionIconSpec::Glyph(glyph::X), "Cancel") {
                cx.intent(Intent::Close(run_prompt_path()));
            }
        });
    }
}

/// One derived display row of an action's log (action-logs.md):
/// one list in log order, attempts as sections.
#[derive(Clone, Debug)]
pub enum LogDisplayRow {
    Section {
        index: usize,
        label: String,
        /// Entries in the section.
        count: usize,
        collapsed: bool,
    },
    Text(String),
    Image {
        entry: usize,
        ordinal: usize,
        image: sqyre_ports::LogImage,
        marks: Vec<sqyre_ports::DesktopRect>,
        /// The hovered or pinned find on this image, stroked on
        /// top of the marks in the zoom view (`action-logs.md`).
        hot: Option<sqyre_ports::DesktopRect>,
    },
    Item {
        entry: usize,
        ordinal: usize,
        card: sqyre_ports::ItemCard,
        /// The hovered or pinned find on this card, as `Image::hot`.
        hot: Option<sqyre_ports::DesktopRect>,
    },
    Detail(String),
    FindsLine(String),
    Find {
        entry: usize,
        find: usize,
        label: String,
        pinned: bool,
        /// The find's context image for its hover tooltip, when it
        /// has one (its own image, or its item card's thumbnail).
        image: Option<sqyre_ports::LogImage>,
        /// The find's rect in that image's pixels, stroked on top
        /// in the tooltip.
        hot: Option<sqyre_ports::DesktopRect>,
        /// Where the find lies on the desktop, for the tooltip's
        /// words.
        screen: sqyre_ports::DesktopRect,
    },
}

/// Flatten log `entries` into display rows: the entries before
/// the first attempt under "Start", each Section its own group;
/// `query` filters entries by any of their lines.
pub fn build_log_rows(
    entries: &[sqyre_ports::LogEntry],
    query: &str,
    collapsed: &std::collections::HashSet<usize>,
    pinned: Option<(usize, usize)>,
    hot_find: Option<(usize, usize)>,
) -> Vec<LogDisplayRow> {
    use sqyre_ports::LogEntry;
    let matches = |entry: &LogEntry| {
        query.trim().is_empty() || entry.lines().iter().any(|line| name_matches(query, line))
    };
    // The hot find's own image (shared buffer) and rect, for the
    // zoom view's on-top stroke (`action-logs.md`).
    let hot_image = hot_find.and_then(|(entry_idx, find_idx)| {
        let find = entries.get(entry_idx)?.finds().get(find_idx)?;
        match &find.context {
            Some(sqyre_ports::FindContext::Image { image, rect }) => {
                Some((image.rgba.clone(), *rect))
            }
            _ => None,
        }
    });
    // Section sizes per entry, in log order.
    let mut counts: Vec<usize> = Vec::new();
    let mut current = 0usize;
    for entry in entries {
        if matches!(entry, LogEntry::Section(_)) {
            current = counts.len();
            counts.push(0);
        } else {
            if counts.is_empty() {
                counts.push(0);
            }
            counts[current] += 1;
        }
    }
    let mut rows = Vec::new();
    let mut section = 0usize;
    let mut ordinal = 0usize;
    let mut started = false;
    for (index, entry) in entries.iter().enumerate() {
        if let LogEntry::Section(label) = entry {
            if started {
                section += 1;
            }
            started = true;
            rows.push(LogDisplayRow::Section {
                index: section,
                label: label.clone(),
                count: counts.get(section).copied().unwrap_or(0),
                collapsed: collapsed.contains(&section),
            });
            continue;
        }
        if !started {
            started = true;
            rows.push(LogDisplayRow::Section {
                index: 0,
                label: "Start".to_string(),
                count: counts.first().copied().unwrap_or(0),
                collapsed: collapsed.contains(&0),
            });
        }
        if !matches(entry) {
            continue;
        }
        match entry {
            LogEntry::Text(text) => rows.push(LogDisplayRow::Text(text.clone())),
            LogEntry::Image(image) => {
                let marks = image
                    .annotations
                    .iter()
                    .map(|annotation| annotation.rect)
                    .collect();
                rows.push(LogDisplayRow::Image {
                    entry: index,
                    ordinal,
                    image: image.clone(),
                    marks,
                    hot: hot_image.as_ref().and_then(|(rgba, rect)| {
                        std::sync::Arc::ptr_eq(rgba, &image.rgba).then_some(*rect)
                    }),
                });
                ordinal += 1;
            }
            LogEntry::Item(card) => {
                rows.push(LogDisplayRow::Item {
                    entry: index,
                    ordinal,
                    card: card.clone(),
                    hot: hot_find
                        .filter(|(entry_idx, _)| *entry_idx == index)
                        .and_then(|(_, find_idx)| card.finds.get(find_idx))
                        .and_then(|find| find_context(find, Some(card)).1),
                });
                ordinal += 1;
                for detail in &card.details {
                    rows.push(LogDisplayRow::Detail(detail.clone()));
                }
                for (find_index, find) in card.finds.iter().enumerate() {
                    let (image, hot) = find_context(find, Some(card));
                    rows.push(LogDisplayRow::Find {
                        entry: index,
                        find: find_index,
                        label: find_label(find),
                        pinned: pinned == Some((index, find_index)),
                        image,
                        hot,
                        screen: find.screen,
                    });
                }
            }
            LogEntry::Finds { text, finds } => {
                rows.push(LogDisplayRow::FindsLine(text.clone()));
                for (find_index, find) in finds.iter().enumerate() {
                    let (image, hot) = find_context(find, None);
                    rows.push(LogDisplayRow::Find {
                        entry: index,
                        find: find_index,
                        label: find_label(find),
                        pinned: pinned == Some((index, find_index)),
                        image,
                        hot,
                        screen: find.screen,
                    });
                }
            }
            LogEntry::Section(_) => {}
        }
    }
    rows
}

/// A find's hover-tooltip context: its own image, or its item
/// card's thumbnail for a step find, with the find's rect in that
/// image's pixels.
fn find_context(
    find: &sqyre_ports::LogFind,
    card: Option<&sqyre_ports::ItemCard>,
) -> (
    Option<sqyre_ports::LogImage>,
    Option<sqyre_ports::DesktopRect>,
) {
    use sqyre_ports::FindContext;
    match &find.context {
        Some(FindContext::Image { image, rect }) => (Some((**image).clone()), Some(*rect)),
        Some(FindContext::Step { rect, .. }) => {
            (card.map(|card| card.thumbnail.clone()), card.map(|_| *rect))
        }
        None => (None, None),
    }
}

fn find_label(find: &sqyre_ports::LogFind) -> String {
    let s = find.screen;
    let at = format!("({},{})-({},{})", s.x, s.y, s.right(), s.bottom());
    match &find.detail {
        Some(detail) => format!("{} — {detail} screen {at}", find.label),
        None => format!("{} screen {at}", find.label),
    }
}

/// The Logs window (Window surface): one action's log, following
/// its entries while shown. Sections collapse by their header
/// button; an image expands to its zoom view on click; a find
/// row pins (its desktop outline is the overlay's to paint).
pub struct LogsWindowView<'a> {
    pub path: Path,
    pub title: String,
    pub rows: &'a [LogDisplayRow],
    pub query: &'a mut String,
    pub expanded_image: Option<usize>,
    pub zoom_states: &'a mut Vec<ImageViewState>,
    /// The find row under the pointer, for its desktop outline
    /// (`action-logs.md`); written here as rows paint.
    pub hovered: &'a mut Option<(usize, usize)>,
}

impl View for LogsWindowView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        cx.horizontal(|cx| {
            cx.search_row("logs", None, self.query, None, None);
            if cx.icon_button_kind(
                ActionIconSpec::Glyph(glyph::ERASER),
                "Clear log",
                sqyre_ui::ButtonKind::Danger,
                true,
                "",
            ) {
                let path = self.path.child(Segment::Field("log-clear"));
                cx.intent(Intent::Edited(path));
            }
        });
        if self.rows.is_empty() {
            cx.text("No logs yet");
            return;
        }
        let expanded = self.expanded_image;
        let mut hidden = false;
        let mut any_hovered = false;
        cx.scroll_vertical(|cx| {
            for row in self.rows {
                match row {
                    LogDisplayRow::Section {
                        index,
                        label,
                        count,
                        collapsed: is_collapsed,
                    } => {
                        hidden = *is_collapsed;
                        let icon = if *is_collapsed {
                            ActionIconSpec::Glyph(glyph::CARET_RIGHT)
                        } else {
                            ActionIconSpec::Glyph(glyph::CARET_DOWN)
                        };
                        let header_clicked = cx.horizontal(|cx| {
                            let clicked = cx.icon_button(icon, &format!("{label} ({count})"));
                            cx.painted_text(&format!("{label} ({count})"));
                            clicked
                        });
                        if header_clicked {
                            let path = self
                                .path
                                .child(Segment::Field("log-section"))
                                .child(Segment::Index(*index));
                            cx.intent(Intent::Edited(path));
                        }
                    }
                    _ if hidden => {}
                    LogDisplayRow::Text(text) | LogDisplayRow::Detail(text) => {
                        cx.text(text);
                    }
                    LogDisplayRow::FindsLine(text) => {
                        cx.text(text);
                    }
                    LogDisplayRow::Image {
                        ordinal,
                        image,
                        marks,
                        hot,
                        ..
                    } => {
                        cx.text(&image.label);
                        if let Some(state) = self.zoom_states.get_mut(*ordinal) {
                            if cx.log_image(
                                image,
                                state,
                                expanded == Some(*ordinal),
                                marks,
                                hot.as_ref(),
                            ) {
                                let path = self
                                    .path
                                    .child(Segment::Field("log-image"))
                                    .child(Segment::Index(*ordinal));
                                cx.intent(Intent::Edited(path));
                            }
                        }
                    }
                    LogDisplayRow::Item {
                        ordinal, card, hot, ..
                    } => {
                        cx.text(&format!("{} — {}", card.title, card.summary));
                        let marks = card
                            .thumbnail
                            .annotations
                            .iter()
                            .map(|annotation| annotation.rect)
                            .collect::<Vec<_>>();
                        if let Some(state) = self.zoom_states.get_mut(*ordinal) {
                            if cx.log_image(
                                &card.thumbnail,
                                state,
                                expanded == Some(*ordinal),
                                &marks,
                                hot.as_ref(),
                            ) {
                                let path = self
                                    .path
                                    .child(Segment::Field("log-image"))
                                    .child(Segment::Index(*ordinal));
                                cx.intent(Intent::Edited(path));
                            }
                        }
                    }
                    LogDisplayRow::Find {
                        entry,
                        find,
                        label,
                        pinned,
                        image,
                        hot,
                        screen,
                    } => {
                        let rest: Vec<sqyre_ports::DesktopRect> = image
                            .as_ref()
                            .map(|image| {
                                image
                                    .annotations
                                    .iter()
                                    .map(|annotation| annotation.rect)
                                    .collect()
                            })
                            .unwrap_or_default();
                        let screen_text = format!(
                            "screen ({},{})–({},{}) · {}×{}",
                            screen.x,
                            screen.y,
                            screen.right(),
                            screen.bottom(),
                            (screen.right() - screen.x).max(0),
                            (screen.bottom() - screen.y).max(0),
                        );
                        let outcome = cx.log_find_row(
                            label,
                            *pinned,
                            image.as_ref(),
                            &rest,
                            hot.as_ref(),
                            &screen_text,
                        );
                        if outcome.hovered {
                            any_hovered = true;
                            *self.hovered = Some((*entry, *find));
                        }
                        if outcome.clicked {
                            let path = self
                                .path
                                .child(Segment::Field("log-find"))
                                .child(Segment::Index(*entry))
                                .child(Segment::Index(*find));
                            cx.intent(Intent::Edited(path));
                        }
                    }
                }
            }
        });
        if !any_hovered {
            *self.hovered = None;
        }
    }
}

/// The field a zoom shortcut edits.
pub fn zoom_field(press: ZoomPress) -> &'static str {
    match press {
        ZoomPress::In => "zoom-in",
        ZoomPress::Out => "zoom-out",
        ZoomPress::Reset => "zoom-reset",
    }
}

/// The path a row menu or choice list opened from the page is
/// reported at (`surfaces.md`).
pub fn menu_path() -> Path {
    Path::named("menu")
}

/// Add `lines` to a prompt's `text`, one bullet each: the first
/// twelve, then how many more there are.
pub(crate) fn push_listed(text: &mut String, lines: &[String]) {
    const SHOWN: usize = 12;
    for line in lines.iter().take(SHOWN) {
        text.push_str(&format!("\n• {line}"));
    }
    if lines.len() > SHOWN {
        text.push_str(&format!("\n…and {} more", lines.len() - SHOWN));
    }
}

/// What a recording made: the actions to add of it, and what to call the
/// points they move to. After the buttons, so a long one hides neither.
fn show_review(cx: &mut ShowCx<'_>, review: &mut Review) {
    cx.scroll_vertical(|cx| {
        for (index, action) in review.actions.iter_mut().enumerate() {
            let label = format!("{}. {}", index + 1, action.label);
            cx.checkbox(&label, &mut action.keep);
        }
        for (index, point) in review.points.iter_mut().enumerate() {
            cx.horizontal(|cx| {
                cx.text(&format!("Point {}", index + 1));
                cx.text_edit("Point name", "", &mut point.name, 0, |_, _| {});
            });
            if let Some(near) = &mut point.near {
                cx.checkbox(&near.label, &mut near.used);
            }
        }
    });
}

/// Where the question about unsaved edits is answered.
pub fn unsaved_path() -> Path {
    Path::named("unsaved")
}

/// Where saving YAML over a changed macro is answered.
pub fn stale_yaml_path() -> Path {
    Path::named("stale-yaml")
}

/// Where a finished recording asks to be added.
pub fn recorded_path() -> Path {
    Path::named("recorded")
}

/// The key recorder's prompt contents (`recording-input.md`):
/// the chord last pressed in words (empty until a key goes
/// down), and whether Save is enabled.
pub struct KeyRecordView {
    pub chord_text: String,
    pub can_save: bool,
}

/// Everything that opens over a page (page-shell): the palette,
/// the hotkey chooser, the Logs window and the run Prompt, plus
/// the shell's own shortcuts (Ctrl/Cmd+K, undo/redo, Add Action,
/// Delete on the selection — surfaces.md's gate: never while a
/// text field holds focus or a blocking surface is open).
pub struct ShellOverlaysView<'a> {
    pub palette_open: bool,
    pub palette_open_now: bool,
    pub palette_query: &'a mut String,
    pub palette_rows: &'a [sqyre_ui::PaletteRowView],
    pub palette_selected: &'a mut usize,
    pub chooser_rows: Option<&'a [ChooserRow]>,
    /// The key recorder's prompt (`recording-input.md`), while open.
    pub key_record: Option<KeyRecordView>,
    /// What a finished recording asks before it is added.
    pub recorded: Option<(&'a str, &'a mut Review)>,
    /// The Logs window's open state (its close button writes it).
    pub logs_open: &'a mut bool,
    pub logs: Option<LogsWindowView<'a>>,
    /// A prompt asking which way to go ahead, while it waits.
    pub choice: Option<ChoicePromptView>,
    /// The first-start prompt: what Sqyre needs, before it asks.
    pub intro: Option<&'a [IntroItem]>,
    pub prompt: Option<RunPromptView<'a>>,
    /// Keys are being recorded, so none is a shortcut.
    pub recording_keys: bool,
    /// A prompt owns the keys.
    pub suspended: bool,
    /// A popup of the action tree's toolbar is open: it owns the
    /// keys the shortcuts would take.
    pub popup_open: bool,
    /// A macro is running: Add Action's shortcut does nothing.
    pub running: bool,
    pub selected_path: Option<Path>,
    /// The action tree shows: the clipboard's shortcuts are its own.
    pub tree_shown: bool,
    pub page: PageKind,
}

impl View for ShellOverlaysView<'_> {
    fn show(&mut self, cx: &mut ShowCx<'_>) {
        // A row menu or choice list opened from the page: egui holds
        // it, so the app learns of it here.
        if (self.logs.is_some() || self.popup_open) && cx.menu_over_page() {
            cx.intent(Intent::Open(menu_path()));
        }
        let presses = cx.key_presses();
        let prompt_open = self.prompt.is_some();
        let blocked = self.suspended || prompt_open || self.chooser_rows.is_some();
        // Zoom changes no data: only a recorder keeps its keys.
        if let Some(press) = presses.zoom.filter(|_| !self.recording_keys) {
            let path = Path::root().child(Segment::Field(zoom_field(press)));
            cx.intent(Intent::Edited(path));
        }
        // Ctrl/Cmd+K toggles the palette, unless a blocking
        // surface owns the keys (a recorder, a confirm, a run
        // Prompt, the chooser): shell.md, surfaces.md.
        if presses.palette && !blocked {
            if self.palette_open {
                cx.intent(Intent::Close(palette_path()));
            } else {
                cx.intent(Intent::Open(palette_path()));
            }
        }
        if self.palette_open && !blocked {
            let outcome = cx.palette(
                &palette_path(),
                self.palette_query,
                self.palette_rows,
                self.palette_selected,
                self.palette_open_now,
            );
            match outcome {
                sqyre_ui::PaletteOutcome::Picked(index) => {
                    let path = palette_path().child(Segment::Index(index));
                    cx.intent(Intent::Edited(path));
                }
                sqyre_ui::PaletteOutcome::QueryChanged | sqyre_ui::PaletteOutcome::EscapeClear => {
                    let path = palette_path().child(Segment::Field("search"));
                    cx.intent(Intent::Edited(path));
                }
                sqyre_ui::PaletteOutcome::EscapeClose | sqyre_ui::PaletteOutcome::Closed => {
                    cx.intent(Intent::Close(palette_path()));
                }
                sqyre_ui::PaletteOutcome::Moved | sqyre_ui::PaletteOutcome::Open => {}
            }
        } else if !blocked && !self.popup_open && !cx.text_focused() {
            if presses.undo {
                cx.intent(Intent::Run(Path::root(), Command::Undo));
            } else if presses.redo {
                cx.intent(Intent::Run(Path::root(), Command::Redo));
            } else if presses.add_action && !self.running {
                cx.intent(Intent::Open(TreePopup::AddAction.path()));
            } else if presses.delete {
                if let Some(path) = &self.selected_path {
                    cx.intent(Intent::Run(path.clone(), Command::Delete));
                }
            }
            let press = cx
                .clipboard_press()
                .filter(|_| self.tree_shown && self.logs.is_none());
            let command = match press {
                Some(ClipboardPress::Copy) => Some(Command::Copy),
                Some(ClipboardPress::Cut) => Some(Command::Cut),
                Some(ClipboardPress::Paste(text)) => {
                    cx.intent(Intent::Paste(text));
                    None
                }
                None => None,
            };
            if let (Some(command), Some(path)) = (command, &self.selected_path) {
                cx.intent(Intent::Run(path.clone(), command));
            }
        }
        // Esc with nothing open returns to the macro page
        // (surfaces.md), the last step of its cascade (a list
        // search field holding the keyboard clears its typed
        // query on the earlier step, in the widget).
        if presses.escape
            && !self.palette_open
            && !blocked
            && self.logs.is_none()
            && !cx.text_focused()
            && self.page != PageKind::Macros
        {
            cx.intent(Intent::Select(PageKind::Macros.path()));
        }
        if let Some(rows) = self.chooser_rows {
            cx.prompt_dialog(&chooser_path(), |cx| {
                cx.text("Choose a macro");
                for (index, row) in rows.iter().enumerate() {
                    match row {
                        ChooserRow::Header(label) => {
                            cx.text(label);
                        }
                        ChooserRow::Macro(name) => {
                            // A macro's name is the choice's
                            // content, not a button's words: the
                            // row itself is the pick.
                            if cx.selectable_row(name, false) {
                                let path = chooser_path().child(Segment::Index(index));
                                cx.intent(Intent::Edited(path));
                            }
                        }
                    }
                }
                if cx.icon_button(ActionIconSpec::Glyph(glyph::X), "Cancel") {
                    cx.intent(Intent::Close(chooser_path()));
                }
            });
        }
        if let Some(record) = &self.key_record {
            cx.recorder_dialog(&key_recorder_path(), |cx| {
                if record.chord_text.is_empty() {
                    cx.text("Press keys…");
                } else {
                    cx.text(&record.chord_text);
                }
                if cx.save_button(
                    ActionIconSpec::Glyph(glyph::CHECK),
                    "Save",
                    record.can_save,
                    "",
                ) {
                    let path = cx.child_path(Segment::Field("key-record-save"));
                    cx.intent(Intent::Edited(path));
                }
                if cx.icon_button(ActionIconSpec::Glyph(glyph::X), "Cancel") {
                    let path = cx.child_path(Segment::Field("key-record-cancel"));
                    cx.intent(Intent::Edited(path));
                }
            });
        }
        if let Some((message, review)) = &mut self.recorded {
            // Esc ended the recording, so it must not drop it too.
            cx.recorder_dialog(&recorded_path(), |cx| {
                cx.confirm_body(
                    &recorded_path(),
                    message,
                    "Add",
                    ActionIconSpec::Glyph(glyph::PLUS),
                    sqyre_ui::ButtonKind::Create,
                );
                show_review(cx, review);
            });
        }
        if let Some(items) = self.intro {
            // Esc does not skip it: what follows asks for these.
            let path = Path::named("intro");
            cx.recorder_dialog(&path, |cx| show_intro(cx, items));
        }
        if let Some(choice) = &self.choice {
            cx.prompt_dialog(&choice.path, |cx| choice.show_body(cx));
        }
        if let Some(logs) = self.logs.as_mut() {
            let path = logs.path.clone();
            let title = logs.title.clone();
            cx.window_surface(&path, &title, self.logs_open, logs);
        }
        if let Some(prompt) = self.prompt.as_mut() {
            let path = run_prompt_path();
            cx.prompt_dialog(&path, |cx| prompt.show_body(cx));
        }
    }
}
