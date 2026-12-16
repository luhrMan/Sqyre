//! The buttons: every button leads with a [`ButtonIcon`] — with its
//! label beside it in a frame, or icon-only and bare at rest (the
//! old app's look, simplified: the frame shows only on hover, press,
//! or keyboard focus). There is no text-only button; menu choice
//! rows in `combo` are the one place plain text acts as a button,
//! because the text is the choice.

use sqyre_next_theme::{Line, Size};

use super::drawn::{Pen, Points};
use super::icon::{paint, ActionIconSpec, ButtonIcon};

/// An icon-first button; `true` when clicked this frame.
pub(crate) fn button(ui: &mut egui::Ui, icon: &ButtonIcon, label: &str) -> bool {
    button_enabled(ui, icon, label, true, "")
}

/// An icon-first button with its response (for callers that
/// read its keyboard focus, the list keys in `lists.md`).
pub(crate) fn button_response(ui: &mut egui::Ui, icon: &ButtonIcon, label: &str) -> egui::Response {
    button_enabled_response(ui, icon, label, true, "")
}

/// A destructive icon-first button (`surfaces.md`): danger-styled
/// (the theme's error colour as its stroke and text), for the
/// choice that destroys saved data beside its Cancel.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn button_danger(ui: &mut egui::Ui, icon: &ButtonIcon, label: &str) -> bool {
    let danger = ui.visuals().error_fg_color;
    let response = match icon {
        ButtonIcon::Glyph(glyph) => {
            let text = egui::RichText::new(format!("{glyph} {label}")).color(danger);
            let response = ui.add(
                egui::Button::new(text)
                    .fill(egui::Color32::TRANSPARENT)
                    .stroke(egui::Stroke::new(1.0, danger)),
            );
            super::labeled(&response, egui::Role::Button, true, label);
            response
        }
        ButtonIcon::Painted(spec) => {
            painted_row(ui, RowIcon::Spec(spec), label, true, true, false, false)
        }
    };
    response.clicked()
}

/// An icon-first button with an enabled state; when disabled, `tip`
/// explains why on hover.
pub(crate) fn button_enabled(
    ui: &mut egui::Ui,
    icon: &ButtonIcon,
    label: &str,
    enabled: bool,
    tip: &str,
) -> bool {
    button_enabled_response(ui, icon, label, enabled, tip).clicked()
}

#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
fn button_enabled_response(
    ui: &mut egui::Ui,
    icon: &ButtonIcon,
    label: &str,
    enabled: bool,
    tip: &str,
) -> egui::Response {
    let response = match icon {
        ButtonIcon::Glyph(glyph) => {
            let response = ui.add_enabled(enabled, egui::Button::new(format!("{glyph} {label}")));
            super::labeled(&response, egui::Role::Button, enabled, label);
            response
        }
        ButtonIcon::Painted(spec) => {
            painted_row(ui, RowIcon::Spec(spec), label, enabled, true, false, false)
        }
    };
    disabled_tip(ui, &response, label, enabled, tip, false);
    response
}

/// An icon-only toggle tab: a bare icon button that keeps its frame
/// while `selected`, so the current page reads at a glance. Its
/// accessible name carries the selected state. `true` when clicked.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn tab_button(
    ui: &mut egui::Ui,
    icon: &ButtonIcon,
    label: &str,
    selected: bool,
) -> bool {
    let response = match icon {
        ButtonIcon::Glyph(glyph) => ui.add(egui::Button::new(*glyph).selected(selected)),
        ButtonIcon::Painted(spec) => {
            painted_row(ui, RowIcon::Spec(spec), label, true, false, true, selected)
        }
    };
    super::selected(&response, egui::Role::Button, true, selected, label);
    crate::surface::Surface::tooltip(&response).show(ui, |ui| {
        ui.label(label);
    });
    response.clicked()
}

/// An icon-only button: no text is drawn, so `label` is required as
/// its accessible name and hover tip — an icon-only button is never
/// unnamed. `true` when clicked this frame.
pub(crate) fn icon_button(ui: &mut egui::Ui, icon: &ButtonIcon, label: &str) -> bool {
    icon_button_enabled(ui, icon, label, true, "")
}

/// An icon-only button with an enabled state; `tip` is the disabled
/// reason, or the label itself when empty.
pub(crate) fn icon_button_enabled(
    ui: &mut egui::Ui,
    icon: &ButtonIcon,
    label: &str,
    enabled: bool,
    tip: &str,
) -> bool {
    let response = icon_only_response(ui, icon, label, enabled);
    disabled_tip(ui, &response, label, enabled, tip, true);
    response.clicked()
}

/// A bare icon-only button's response, for callers that anchor a
/// popup on it (the picker slot). The label is its accessible name
/// and hover tip; no frame shows until hover, press, or focus.
pub(crate) fn icon_only_response(
    ui: &mut egui::Ui,
    icon: &ButtonIcon,
    label: &str,
    enabled: bool,
) -> egui::Response {
    let spec = match icon {
        ButtonIcon::Glyph(glyph) => ActionIconSpec::Glyph(glyph),
        ButtonIcon::Painted(spec) => spec.clone(),
    };
    let response = painted_row(ui, RowIcon::Spec(&spec), label, enabled, false, true, false);
    if enabled {
        crate::surface::Surface::tooltip(&response).show(ui, |ui| {
            ui.label(label);
        });
    }
    response
}

/// A bare icon-only button showing a texture instead of a glyph:
/// the running-program row's process icon, with the same hit size
/// and hover chrome as [`icon_only_response`]. The label is its
/// accessible name and hover tip; no frame shows until hover,
/// press, or focus.
pub(crate) fn icon_image_response(
    ui: &mut egui::Ui,
    tex: egui::TextureId,
    label: &str,
    enabled: bool,
) -> egui::Response {
    let response = painted_row(
        ui,
        RowIcon::Texture(tex),
        label,
        enabled,
        false,
        true,
        false,
    );
    if enabled {
        crate::surface::Surface::tooltip(&response).show(ui, |ui| {
            ui.label(label);
        });
    }
    response
}

/// What a button row paints in its icon box: a painted spec, or a
/// texture (a process icon the renderer resolved from its store).
enum RowIcon<'a> {
    Spec(&'a ActionIconSpec),
    Texture(egui::TextureId),
}

/// The disabled reason as a tip; an icon-only button falls back to
/// its label, so hovering a disabled icon button still names it.
fn disabled_tip(
    ui: &mut egui::Ui,
    response: &egui::Response,
    label: &str,
    enabled: bool,
    tip: &str,
    icon_only: bool,
) {
    if enabled {
        return;
    }
    let text = if !tip.is_empty() {
        tip
    } else if icon_only {
        label
    } else {
        return;
    };
    crate::surface::Surface::tooltip_disabled(response).show(ui, |ui| {
        ui.label(text);
    });
}

/// A button row (icon box, then label unless `show_text` is off),
/// measured and allocated as one click sense, painted over the
/// button visuals for its state. Bare rows (icon-only) paint no
/// chrome at rest — only on hover, press, or keyboard focus.
fn painted_row(
    ui: &mut egui::Ui,
    icon: RowIcon,
    label: &str,
    enabled: bool,
    show_text: bool,
    bare: bool,
    selected: bool,
) -> egui::Response {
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
    let hovered = response.hovered();
    let down = response.is_pointer_button_down_on();
    let (fill, stroke) = if bare && !selected && !(enabled && (hovered || down)) {
        (egui::Color32::TRANSPARENT, egui::Stroke::NONE)
    } else if !enabled {
        (
            visuals.widgets.inactive.weak_bg_fill,
            visuals.widgets.inactive.bg_stroke,
        )
    } else if down {
        (
            visuals.widgets.active.bg_fill,
            visuals.widgets.active.bg_stroke,
        )
    } else if hovered {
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
    let pen = Pen::new(ui.painter());
    // egui's button visuals carry one uniform corner radius.
    let radius = Points::measured(f32::from(visuals.widgets.inactive.corner_radius.nw));
    if fill != egui::Color32::TRANSPARENT || stroke.width > 0.0 {
        pen.rect(rect, radius, fill, stroke, egui::StrokeKind::Inside);
    }
    if bare && response.has_focus() {
        pen.rect_stroke(
            rect.expand(Line::Mark.width()),
            radius,
            visuals.selection.stroke,
            egui::StrokeKind::Outside,
        );
    }
    let color = if enabled {
        visuals.text_color()
    } else {
        visuals.weak_text_color()
    };
    let icon_rect = egui::Rect::from_min_size(
        rect.min + egui::vec2(spacing.button_padding.x, (rect.height() - icon_side) / 2.0),
        egui::vec2(icon_side, icon_side),
    );
    match icon {
        RowIcon::Spec(spec) => paint(ui.painter(), icon_rect, spec, color),
        RowIcon::Texture(tex) => {
            let uv = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::ONE);
            pen.image(tex, icon_rect, uv, egui::Color32::WHITE);
        }
    }
    if let Some(galley) = galley {
        let text_pos = egui::pos2(
            icon_rect.max.x + spacing.item_spacing.x,
            rect.center().y - galley.rect.height() / 2.0,
        );
        pen.galley(text_pos, galley, color);
    }
    super::labeled(&response, egui::Role::Button, enabled, label);
    response
}
