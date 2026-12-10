//! The shared text-edit primitive: one place for edit width, hint-as-name
//! AccessKit, and the integer stepper column.

use std::ops::RangeInclusive;

use egui::text_edit::TextEditOutput;

use super::fields::{finite_room, name_edit_width, W_TEXT};

/// Width of a [`TextEdit`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum TextWidth {
    /// [`W_TEXT`], the labeled-field width.
    Standard,
    /// `desired_width(w)`; `f32::INFINITY` takes egui's available width.
    Fixed(f32),
    /// The row's remaining finite width (never infinite inside a scroller).
    Fill,
    /// Hug the text (or hint while empty) via [`name_edit_width`]; for Name
    /// fields on catalog entities and rename rows.
    Name,
}

/// The shared single/multi-line text edit — use through [`egui::Ui::add`] /
/// [`egui::Ui::add_enabled`], or [`TextEdit::show`] when the caller needs the
/// cursor or galley.
///
/// A non-empty [`TextEdit::hint`] is also the AccessKit name: a hint alone is
/// not a name to assistive tech.
#[must_use = "add the edit to a Ui"]
pub(crate) struct TextEdit<'a> {
    text: &'a mut String,
    multiline: bool,
    id: Option<egui::Id>,
    hint: &'a str,
    tip: &'a str,
    width: Option<TextWidth>,
    rows: Option<usize>,
    font: Option<egui::TextStyle>,
    frame: Option<egui::Frame>,
    return_key: Option<Option<egui::KeyboardShortcut>>,
    read_only: bool,
    steppers: Option<RangeInclusive<i32>>,
    layouter: Option<&'a mut Layouter>,
    tab_indents: bool,
    margin: Option<egui::Margin>,
}

/// Lays text out (syntax colors, …) for [`TextEdit::layouter`].
pub(crate) type Layouter =
    dyn FnMut(&egui::Ui, &dyn egui::TextBuffer, f32) -> std::sync::Arc<egui::Galley>;

impl<'a> TextEdit<'a> {
    fn new(text: &'a mut String, multiline: bool) -> Self {
        Self {
            text,
            multiline,
            id: None,
            hint: "",
            tip: "",
            width: None,
            rows: None,
            font: None,
            frame: None,
            return_key: None,
            read_only: false,
            steppers: None,
            layouter: None,
            tab_indents: false,
            margin: None,
        }
    }

    pub(crate) fn singleline(text: &'a mut String) -> Self {
        Self::new(text, false)
    }

    pub(crate) fn multiline(text: &'a mut String) -> Self {
        Self::new(text, true)
    }

    /// Stable widget id (focus survives siblings appearing / disappearing).
    pub(crate) fn id(mut self, id: egui::Id) -> Self {
        self.id = Some(id);
        self
    }

    /// Placeholder text, also announced as the AccessKit name.
    pub(crate) fn hint(mut self, hint: &'a str) -> Self {
        self.hint = hint;
        self
    }

    /// Hover help; empty shows no tooltip.
    pub(crate) fn tip(mut self, tip: &'a str) -> Self {
        self.tip = tip;
        self
    }

    /// Edit width; egui's default when unset.
    pub(crate) fn width(mut self, width: TextWidth) -> Self {
        self.width = Some(width);
        self
    }

    /// Visible rows of a multiline edit.
    pub(crate) fn rows(mut self, rows: usize) -> Self {
        self.rows = Some(rows);
        self
    }

    pub(crate) fn font(mut self, style: egui::TextStyle) -> Self {
        self.font = Some(style);
        self
    }

    pub(crate) fn frame(mut self, frame: egui::Frame) -> Self {
        self.frame = Some(frame);
        self
    }

    /// Key that inserts a newline in a multiline edit; `None` disables it.
    pub(crate) fn return_key(mut self, key: Option<egui::KeyboardShortcut>) -> Self {
        self.return_key = Some(key);
        self
    }

    /// Selectable and copyable, not editable.
    pub(crate) fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }

    /// Lay the text out with `layouter` (a code editor's syntax colors).
    pub(crate) fn layouter(mut self, layouter: &'a mut Layouter) -> Self {
        self.layouter = Some(layouter);
        self
    }

    /// Tab indents instead of moving focus (a code editor).
    pub(crate) fn tab_indents(mut self) -> Self {
        self.tab_indents = true;
        self
    }

    /// Inner margin around the text (a code editor's line-number gutter).
    pub(crate) fn margin(mut self, margin: egui::Margin) -> Self {
        self.margin = Some(margin);
        self
    }

    /// Reserve the S-stroke stepper column on the right edge — the same
    /// steppers `num_entry` fields get. They appear only while the text
    /// parses as a pure integer; steps clamp to `range`.
    pub(crate) fn steppers(mut self, range: RangeInclusive<i32>) -> Self {
        self.steppers = Some(range);
        self
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "the TextEdit primitive wraps the raw egui builder"
    )]
    pub(crate) fn show(self, ui: &mut egui::Ui) -> TextEditOutput {
        let Self {
            text,
            multiline,
            id,
            hint,
            tip,
            width,
            rows,
            font,
            frame,
            return_key,
            read_only,
            steppers,
            layouter,
            tab_indents,
            margin,
        } = self;
        let width = width.map(|w| match w {
            TextWidth::Standard => W_TEXT,
            TextWidth::Fixed(w) => w,
            TextWidth::Fill => finite_room(ui).max(24.0),
            TextWidth::Name => name_edit_width(ui, text, hint),
        });
        let mut edit = if multiline {
            egui::TextEdit::multiline(&mut *text)
        } else {
            egui::TextEdit::singleline(&mut *text)
        };
        if let Some(id) = id {
            edit = edit.id(id);
        }
        if !hint.is_empty() {
            edit = edit.hint_text(hint);
        }
        if let Some(w) = width {
            edit = edit.desired_width(w);
        }
        if let Some(rows) = rows {
            edit = edit.desired_rows(rows);
        }
        if let Some(style) = font {
            edit = edit.font(style);
        }
        if let Some(frame) = frame {
            edit = edit.frame(frame);
        }
        if let Some(key) = return_key {
            edit = edit.return_key(key);
        }
        if read_only {
            edit = edit.interactive(false);
        }
        if steppers.is_some() {
            edit = edit.margin(super::num_entry::TEXT_STEPPER_MARGIN);
        }
        if let Some(margin) = margin {
            edit = edit.margin(margin);
        }
        if let Some(layouter) = layouter {
            edit = edit.layouter(layouter);
        }
        if tab_indents {
            edit = edit.lock_focus(true);
        }
        let mut output = edit.show(ui);
        output.response.response = crate::help::tip(output.response.response, tip);
        if let Some(range) = steppers {
            let resp = &output.response.response;
            super::num_entry::string_steppers(ui, resp.id, resp.rect, text, range);
        }
        if !hint.is_empty() {
            let enabled = ui.is_enabled();
            let label = hint.to_owned();
            output.response.response.widget_info(|| {
                egui::WidgetInfo::labeled(egui::WidgetType::TextEdit, enabled, label.clone())
            });
        }
        output
    }
}

impl egui::Widget for TextEdit<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        self.show(ui).response.response
    }
}
