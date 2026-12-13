//! The buttons: app-facing buttons lead with a [`ButtonIcon`] and
//! keep their label as the accessible name; the renderer's own row
//! and menu buttons are text-only and stay below this module.

use sqyre_next_theme::Size;

use super::icon::{paint, ButtonIcon};

/// A text button for the renderer's own rows (steppers, Remove);
/// `true` when clicked this frame. App views do not reach this:
/// their buttons go through `ShowCx` and lead with an icon.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn text_button(ui: &mut egui::Ui, label: &str) -> bool {
    ui.add(egui::Button::new(label)).clicked()
}

/// An icon-first button; `true` when clicked this frame.
pub(crate) fn button(ui: &mut egui::Ui, icon: &ButtonIcon, label: &str) -> bool {
    button_enabled(ui, icon, label, true, "")
}

/// An icon-first button with an enabled state; when disabled, `tip`
/// explains why on hover.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn button_enabled(
    ui: &mut egui::Ui,
    icon: &ButtonIcon,
    label: &str,
    enabled: bool,
    tip: &str,
) -> bool {
    let clicked = match icon {
        ButtonIcon::Glyph(glyph) => {
            let response = ui.add_enabled(enabled, egui::Button::new(format!("{glyph} {label}")));
            super::labeled(&response, egui::WidgetType::Button, enabled, label);
            if !enabled && !tip.is_empty() {
                response.clone().on_disabled_hover_text(tip);
            }
            response.clicked()
        }
        ButtonIcon::Painted(spec) => painted_button(ui, spec, label, enabled, tip, true),
    };
    clicked
}

/// An icon-only button: no text is drawn, so `label` is required as
/// its accessible name and hover tip — an icon-only button is never
/// unnamed. `true` when clicked this frame.
pub(crate) fn icon_button(ui: &mut egui::Ui, icon: &ButtonIcon, label: &str) -> bool {
    icon_button_enabled(ui, icon, label, true, "")
}

/// An icon-only button with an enabled state; `tip` is the disabled
/// reason, or the label itself when empty.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn icon_button_enabled(
    ui: &mut egui::Ui,
    icon: &ButtonIcon,
    label: &str,
    enabled: bool,
    tip: &str,
) -> bool {
    match icon {
        ButtonIcon::Glyph(glyph) => {
            let response = ui.add_enabled(enabled, egui::Button::new(*glyph));
            super::labeled(&response, egui::WidgetType::Button, enabled, label);
            if enabled {
                crate::surface::tooltip(&response, label);
            } else if !tip.is_empty() {
                response.clone().on_disabled_hover_text(tip);
            } else {
                response.clone().on_disabled_hover_text(label);
            }
            response.clicked()
        }
        ButtonIcon::Painted(spec) => painted_button(ui, spec, label, enabled, tip, false),
    }
}

/// A button leading with a hand-painted icon: the row (icon box,
/// then label) is measured, allocated as one click sense, and
/// painted over the button visuals for its state.
fn painted_button(
    ui: &mut egui::Ui,
    spec: &super::icon::ActionIconSpec,
    label: &str,
    enabled: bool,
    tip: &str,
    show_text: bool,
) -> bool {
    let spacing = ui.spacing().clone();
    let icon_side = Size::Icon.points();
    let galley = if show_text {
        Some(ui.fonts_mut(|fonts| {
            fonts.layout_no_wrap(
                label.to_string(),
                egui::FontId::default(),
                egui::Color32::WHITE,
            )
        }))
    } else {
        None
    };
    let text_width = galley.as_ref().map_or(0.0, |g| g.rect.width());
    let text_height = galley.as_ref().map_or(0.0, |g| g.rect.height());
    let gap = if show_text {
        spacing.item_spacing.x
    } else {
        0.0
    };
    let desired = egui::vec2(
        icon_side + gap + text_width + spacing.button_padding.x * 2.0,
        icon_side.max(text_height) + spacing.button_padding.y * 2.0,
    );
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(desired, sense);
    let visuals = &ui.style().visuals;
    let (fill, stroke) = if !enabled {
        (
            visuals.widgets.inactive.weak_bg_fill,
            visuals.widgets.inactive.bg_stroke,
        )
    } else if response.is_pointer_button_down_on() {
        (
            visuals.widgets.active.bg_fill,
            visuals.widgets.active.bg_stroke,
        )
    } else if response.hovered() {
        (
            visuals.widgets.hovered.bg_fill,
            visuals.widgets.hovered.bg_stroke,
        )
    } else {
        (
            visuals.widgets.inactive.bg_fill,
            visuals.widgets.inactive.bg_stroke,
        )
    };
    ui.painter().rect(
        rect,
        visuals.widgets.inactive.corner_radius,
        fill,
        stroke,
        egui::StrokeKind::Inside,
    );
    let color = if enabled {
        visuals.text_color()
    } else {
        visuals.weak_text_color()
    };
    let icon_rect = egui::Rect::from_min_size(
        rect.min + egui::vec2(spacing.button_padding.x, (rect.height() - icon_side) / 2.0),
        egui::vec2(icon_side, icon_side),
    );
    paint(ui.painter(), icon_rect, spec, color);
    if let Some(galley) = galley {
        let text_pos = egui::pos2(
            icon_rect.max.x + spacing.item_spacing.x,
            rect.center().y - galley.rect.height() / 2.0,
        );
        ui.painter().galley(text_pos, galley, color);
    }
    super::labeled(&response, egui::WidgetType::Button, enabled, label);
    if enabled {
        if !show_text {
            crate::surface::tooltip(&response, label);
        }
    } else if !tip.is_empty() {
        response.clone().on_disabled_hover_text(tip);
    } else if !show_text {
        response.clone().on_disabled_hover_text(label);
    }
    response.clicked()
}
