//! The one button primitive every Sqyre button, chip, segment, and menu entry
//! is built on.
//!
//! [`Button`] owns sizing ([`icon_btn_side`] tall, so buttons and entry boxes
//! share a row height), resting / hover / press / selected chrome, the keyboard
//! focus ring, tone colors, hover text, and the AccessKit name. Presets
//! ([`Button::icon`], [`Button::cancel`], [`Button::refresh`], [`Button::add`], [`super::menu_item`], …) only
//! pick content and tone. Raw `egui::Button` / `Ui::button` / `Ui::small_button`
//! / `Ui::selectable_label` are disallowed outside this module (`clippy.toml`).

use super::icon_button::{
    icon_btn_font, icon_btn_side, note_icon_button_took_pointer, paint_keyboard_focus_ring,
    PHOSPHOR_FILL_FAMILY,
};

/// What a [`Button`] shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ButtonContent<'a> {
    /// A label.
    Text(&'a str),
    /// A single glyph in a square cell; requires a tip (the AccessKit name).
    Icon(&'a str),
}

/// Foreground color role of a [`Button`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum ButtonTone {
    /// Interactive text color.
    #[default]
    Default,
    /// The active accent (links, "go" affordances, toggles that are on).
    Accent,
    /// Green start / add / confirm.
    Start,
    /// Red stop / remove / cancel / destructive.
    Danger,
    /// A caller color (action-category glyphs).
    Custom(egui::Color32),
}

impl ButtonTone {
    /// [`Self::Accent`] while `active` (a non-default filter, an open panel),
    /// else [`Self::Default`].
    pub(crate) fn accent_if(active: bool) -> Self {
        if active {
            Self::Accent
        } else {
            Self::Default
        }
    }

    fn color(self) -> Option<egui::Color32> {
        let t = crate::theme::tokens();
        match self {
            Self::Default => None,
            Self::Accent => Some(t.accent),
            Self::Start => Some(t.run_start),
            Self::Danger => Some(t.run_stop),
            Self::Custom(c) => Some(c),
        }
    }
}

/// How a [`Button`] is framed at rest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ButtonFrame {
    /// Control fill + hairline at rest (text buttons).
    Resting,
    /// Bare at rest; hover / press / selected fill only (icons, menu entries,
    /// chips).
    Bare,
}

/// Accessible role a [`Button`] announces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ButtonRole {
    Button,
    /// On/off toggle: announces `selected` as a checkbox and paints no
    /// selected fill (the caller shows state with tone / glyph).
    Toggle,
}

/// The shared button primitive — use through [`egui::Ui::add`] /
/// [`egui::Ui::add_enabled`].
#[must_use = "add the button to a Ui"]
pub(crate) struct Button<'a> {
    content: ButtonContent<'a>,
    tone: ButtonTone,
    frame: ButtonFrame,
    tip: Option<&'a str>,
    selected: Option<bool>,
    role: ButtonRole,
    fill_glyph: bool,
    /// Menu entry: left-aligned label over the whole justified frame.
    menu: bool,
}

impl<'a> Button<'a> {
    fn new(content: ButtonContent<'a>, frame: ButtonFrame) -> Self {
        Self {
            content,
            tone: ButtonTone::Default,
            frame,
            tip: None,
            selected: None,
            role: ButtonRole::Button,
            fill_glyph: false,
            menu: false,
        }
    }

    /// Framed text button.
    pub(crate) fn text(text: &'a str) -> Self {
        Self::new(ButtonContent::Text(text), ButtonFrame::Resting)
    }

    /// Bare square glyph button; `tip` is the hover text and AccessKit name.
    pub(crate) fn icon(glyph: &'a str, tip: &'a str) -> Self {
        Self::new(ButtonContent::Icon(glyph), ButtonFrame::Bare).tip(tip)
    }

    /// Icon-only add control (`+` in start styling).
    pub(crate) fn add(tip: &'a str) -> Self {
        Self::icon(egui_phosphor::regular::PLUS, tip).tone(ButtonTone::Start)
    }

    /// Icon-only remove/delete control (`✕` in danger styling).
    pub(crate) fn remove(tip: &'a str) -> Self {
        Self::icon(egui_phosphor::regular::X, tip).tone(ButtonTone::Danger)
    }

    /// Red `✕` — cancel / dismiss / abort (dialog no, close a floater, disarm a
    /// picker). `tip` names what is cancelled.
    pub(crate) fn cancel(tip: &'a str) -> Self {
        Self::icon(egui_phosphor::regular::X, tip).tone(ButtonTone::Danger)
    }

    /// Red eraser — empties a field, selection, filter, or binding. `tip` names
    /// what is cleared. Cancel / dismiss stays [`Self::cancel`].
    pub(crate) fn clear(tip: &'a str) -> Self {
        Self::icon(egui_phosphor::regular::ERASER, tip).tone(ButtonTone::Danger)
    }

    /// Green `✓` — the yes side of confirm rows (`no` is [`Self::cancel`]).
    /// `tip` keeps the action verb ("Delete", "Overwrite", …) as the AccessKit
    /// name and hover text.
    pub(crate) fn confirm(tip: &'a str) -> Self {
        Self::icon(egui_phosphor::regular::CHECK, tip).tone(ButtonTone::Start)
    }

    /// Clockwise arrow — refresh / reload / re-check. `tip` names what is
    /// refreshed.
    pub(crate) fn refresh(tip: &'a str) -> Self {
        Self::icon(egui_phosphor::regular::ARROW_CLOCKWISE, tip)
    }

    /// Icon-only record control (`●` in danger styling).
    pub(crate) fn record(tip: &'a str) -> Self {
        Self::icon("●", tip).tone(ButtonTone::Danger)
    }

    /// Bare selectable chip / segment / list choice: fill marks `selected`.
    pub(crate) fn chip(text: &'a str, selected: bool) -> Self {
        Self::new(ButtonContent::Text(text), ButtonFrame::Bare).selected(selected)
    }

    /// Bare left-aligned menu entry; fills the row in a justified menu layout.
    pub(crate) fn menu(text: &'a str) -> Self {
        let mut b = Self::new(ButtonContent::Text(text), ButtonFrame::Bare);
        b.menu = true;
        b
    }

    pub(crate) fn tone(mut self, tone: ButtonTone) -> Self {
        self.tone = tone;
        self
    }

    /// Hover text (and AccessKit name for icon content).
    pub(crate) fn tip(mut self, tip: &'a str) -> Self {
        self.tip = Some(tip);
        self
    }

    /// Paint and announce the selected (active) state.
    pub(crate) fn selected(mut self, selected: bool) -> Self {
        self.selected = Some(selected);
        self
    }

    /// Announce an on/off toggle; `on` also swaps the glyph to Phosphor Fill.
    pub(crate) fn toggle(mut self, on: bool) -> Self {
        self.role = ButtonRole::Toggle;
        self.selected = Some(on);
        self.fill_glyph = on;
        self
    }

    fn label(&self) -> &'a str {
        match self.content {
            ButtonContent::Icon(glyph) => self.tip.unwrap_or(glyph),
            ButtonContent::Text(text) => text,
        }
    }

    fn display(&self) -> &'a str {
        match self.content {
            ButtonContent::Text(text) | ButtonContent::Icon(text) => text,
        }
    }

    fn font(&self, ui: &egui::Ui) -> egui::FontId {
        let font = icon_btn_font(ui);
        if self.fill_glyph {
            egui::FontId::new(
                font.size,
                egui::FontFamily::Name(PHOSPHOR_FILL_FAMILY.into()),
            )
        } else {
            font
        }
    }
}

/// Fill and stroke behind a button for its current state; `None` paints nothing.
fn chrome(
    ui: &egui::Ui,
    response: &egui::Response,
    frame: ButtonFrame,
    selected: bool,
) -> Option<(egui::Color32, egui::Stroke)> {
    let visuals = ui.style().interact(response);
    let resting = matches!(
        response.widget_state(),
        egui::widget_style::WidgetState::Inactive | egui::widget_style::WidgetState::Noninteractive
    ) || !response.enabled();
    // Keyboard focus is painted once by `paint_keyboard_focus_ring`.
    let stroke = if response.has_focus() {
        egui::Stroke::NONE
    } else {
        visuals.bg_stroke
    };
    if selected {
        let fill = if resting {
            crate::theme::tokens().accent_selected
        } else {
            visuals.weak_bg_fill
        };
        return Some((fill, stroke));
    }
    match (frame, resting) {
        (ButtonFrame::Bare, true) => None,
        (ButtonFrame::Resting, true) => Some((visuals.weak_bg_fill, visuals.bg_stroke)),
        (_, false) => Some((visuals.weak_bg_fill, stroke)),
    }
}

/// Keep egui's control row (`spacing.interact_size.y`) as tall as a button,
/// so `ui.horizontal` rows, checkboxes, and combos line up with buttons and
/// entry boxes. Runs at the start of every pass: [`icon_btn_side`] follows
/// the live font metrics, which change with Font size and zoom. Registering
/// twice is a no-op.
pub(crate) fn install_control_row_height(ctx: &egui::Context) {
    let flag = egui::Id::new("sqyre_control_row_height_installed");
    if ctx.data(|d| d.get_temp::<bool>(flag)).unwrap_or(false) {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(flag, true));
    ctx.on_begin_pass(
        "sqyre_control_row_height",
        std::sync::Arc::new(|ui: &mut egui::Ui| {
            let side = icon_btn_side(ui);
            if ui.ctx().global_style().spacing.interact_size.y != side {
                ui.ctx()
                    .all_styles_mut(|style| style.spacing.interact_size.y = side);
            }
            ui.spacing_mut().interact_size.y = side;
        }),
    );
}

/// Hover / press chrome of a bare button, for custom-painted hit targets.
pub(crate) fn paint_bare_chrome(ui: &egui::Ui, rect: egui::Rect, response: &egui::Response) {
    if let Some((fill, stroke)) = chrome(ui, response, ButtonFrame::Bare, false) {
        paint_fill(ui, rect, fill, stroke);
    }
}

fn paint_fill(ui: &egui::Ui, rect: egui::Rect, fill: egui::Color32, stroke: egui::Stroke) {
    ui.painter().rect(
        rect,
        egui::CornerRadius::same(crate::theme::RADIUS_SM),
        fill,
        stroke,
        egui::StrokeKind::Inside,
    );
}

impl egui::Widget for Button<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let enabled = ui.is_enabled();
        let side = icon_btn_side(ui);
        let font = self.font(ui);
        let galley = ui.painter().layout_no_wrap(
            self.display().to_owned(),
            font,
            egui::Color32::PLACEHOLDER,
        );
        let pad_x = ui.spacing().button_padding.x;
        let width = match self.content {
            ButtonContent::Icon(_) => side,
            _ => (galley.size().x + 2.0 * pad_x).max(side),
        };
        let (rect, response) =
            ui.allocate_exact_size(egui::vec2(width, side), egui::Sense::click());
        // A justified menu column widens the frame past the label; the entry
        // highlights across all of it.
        let rect = if self.menu { response.rect } else { rect };

        if ui.is_rect_visible(rect) {
            let paint_selected = self.role == ButtonRole::Button && self.selected == Some(true);
            if let Some((fill, stroke)) = chrome(ui, &response, self.frame, paint_selected) {
                paint_fill(ui, rect, fill, stroke);
            }
            let fg = self
                .tone
                .color()
                .unwrap_or_else(|| ui.style().interact(&response).text_color());
            if self.menu {
                let pos = egui::pos2(rect.left() + pad_x, rect.center().y - galley.size().y / 2.0);
                ui.painter().galley(pos, galley, fg);
            } else {
                crate::theme::paint_galley_centered(ui, rect, galley, fg);
            }
            paint_keyboard_focus_ring(ui, rect, &response);
        }

        // Paired label→focus must not run when a button owns the press;
        // otherwise focus lands on the next focusable sibling.
        if response.clicked() || response.is_pointer_button_down_on() {
            note_icon_button_took_pointer(ui);
        }

        let label = self.label();
        let (role, selected) = (self.role, self.selected);
        response.widget_info(|| match (role, selected) {
            (ButtonRole::Toggle, Some(on)) => {
                egui::WidgetInfo::selected(egui::WidgetType::Checkbox, enabled, on, label)
            }
            (_, Some(on)) => {
                egui::WidgetInfo::selected(egui::WidgetType::Button, enabled, on, label)
            }
            (_, None) => egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, label),
        });
        match self.tip {
            Some(tip) => response.on_hover_text(tip).on_disabled_hover_text(tip),
            None => response,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_icon_paints_active_state() {
        fn filled_rect_count(selected: bool) -> usize {
            let ctx = egui::Context::default();
            let output = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.add(Button::icon("X", "Macros").selected(selected));
            });
            let n = output
                .shapes
                .iter()
                .filter(|clipped| {
                    matches!(
                        &clipped.shape,
                        egui::Shape::Rect(rect) if rect.fill != egui::Color32::TRANSPARENT
                    )
                })
                .count();
            output.drop_without_applying_deltas();
            n
        }
        assert!(
            filled_rect_count(true) > filled_rect_count(false),
            "selected icon button must paint active state"
        );
    }

    fn rect_of(b: impl FnOnce(&mut egui::Ui) -> egui::Response) -> (egui::Rect, f32) {
        let ctx = egui::Context::default();
        let mut out = (egui::Rect::NOTHING, 0.0);
        let mut b = Some(b);
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let side = icon_btn_side(ui);
            if let Some(b) = b.take() {
                out = (b(ui).rect, side);
            }
        });
        output.drop_without_applying_deltas();
        out
    }

    #[test]
    fn text_and_icon_buttons_share_entry_height() {
        let (text, side) = rect_of(|ui| ui.add(Button::text("Copy text")));
        let (icon, _) = rect_of(|ui| ui.add(Button::icon("+", "Add")));
        assert_eq!(text.height(), side);
        assert_eq!(icon.height(), side);
        assert_eq!(icon.width(), side, "icon buttons are square");
        assert!(text.width() > side, "text buttons fit their label");
    }

    #[test]
    fn menu_entry_fills_justified_menu_width() {
        let (menu, _) = rect_of(|ui| {
            ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                ui.set_width(200.0);
                let r = ui.add(Button::menu("Edit"));
                assert_eq!(r.rect.width(), 200.0);
                r
            })
            .inner
        });
        assert!(menu.width() > 0.0);
    }

    fn filled_rects(selected: bool) -> usize {
        let ctx = egui::Context::default();
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = ui.add(Button::chip("Text", selected));
        });
        let n = output
            .shapes
            .iter()
            .filter(|c| {
                matches!(&c.shape, egui::Shape::Rect(r) if r.fill != egui::Color32::TRANSPARENT)
            })
            .count();
        output.drop_without_applying_deltas();
        n
    }

    #[test]
    fn selected_chip_paints_fill_and_unselected_chip_is_bare() {
        assert_eq!(filled_rects(false), 0);
        assert!(filled_rects(true) > 0);
    }
}
