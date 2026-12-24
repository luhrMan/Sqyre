//! The one button: icon-only, in a fixed icon box, bare at rest
//! (its frame shows only on hover, press, keyboard focus, or
//! while selected as a tab). There is no text-drawn button: a
//! command's words live in its accessible name and hover tip, so
//! every button costs the same size and paired buttons in a row
//! align. The only text that acts as a button is a choice over
//! user names (a list row), where the text is the content.
//!
//! What a button *does* tints its icon ([`ButtonKind`]): a
//! delete/clear paints danger red, an add/create paints the
//! palette's success green, everything else the text colour.
//! The tint is part of the one widget, so call sites cannot
//! pick a presentation of their own.

use sqyre_theme::{Line, Size, Theme};

use super::drawn::{Pen, Points};
use super::icon::{paint, ActionIconSpec, ButtonIcon};
use super::texture::{TextureKey, TextureStore};

/// What a button does to saved or draft data, as its tint
/// (`layout.md`): red destroys or clears, green adds or
/// creates, neutral everything else (run, save, cancel,
/// navigate, edit). The caller picks the kind; the widget
/// picks the colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// The plain text colour.
    Neutral,
    /// Delete, clear, remove, revoke: danger.
    Danger,
    /// New, add, create: success green.
    Create,
}

impl ButtonKind {
    fn color(self, ui: &egui::Ui, theme: &Theme) -> egui::Color32 {
        match self {
            Self::Neutral => ui.visuals().text_color(),
            Self::Danger => ui.visuals().error_fg_color,
            Self::Create => crate::shell::to_egui_color(theme.palette().success),
        }
    }
}

/// A neutral icon-only button; `true` when clicked this frame.
pub(crate) fn icon_button(ui: &mut egui::Ui, icon: &ButtonIcon, label: &str) -> bool {
    icon_button_enabled(ui, icon, label, true, "")
}

/// A neutral icon-only button with an enabled state; `tip` is the
/// disabled reason, or the label itself when empty.
pub(crate) fn icon_button_enabled(
    ui: &mut egui::Ui,
    icon: &ButtonIcon,
    label: &str,
    enabled: bool,
    tip: &str,
) -> bool {
    icon_button_tinted(ui, icon, label, enabled_color(ui), enabled, tip)
}

/// An icon-only button tinted by what it does, with an enabled
/// state; `tip` is the disabled reason, or the label itself
/// when empty.
pub(crate) fn icon_button_kind(
    ui: &mut egui::Ui,
    icon: &ButtonIcon,
    label: &str,
    kind: ButtonKind,
    theme: &Theme,
    enabled: bool,
    tip: &str,
) -> bool {
    icon_button_tinted(ui, icon, label, kind.color(ui, theme), enabled, tip)
}

/// Run, with a halo behind it while it can be pressed and `glow`: a steady
/// one, stronger under the pointer, so that an idle window draws nothing.
pub(crate) fn run_button(
    ui: &mut egui::Ui,
    theme: &Theme,
    enabled: bool,
    glow: bool,
    tip: &str,
) -> bool {
    let under = ui.painter().add(egui::Shape::Noop);
    let icon = ButtonIcon::Glyph(super::icon::glyph::PLAY);
    let color = enabled_color(ui);
    let response = icon_row(ui, RowIcon::Spec(icon.spec()), "Run", enabled, false, color);
    if enabled && glow {
        let green = crate::shell::to_egui_color(theme.palette().run_start);
        let peak = if response.hovered() { 0.14 } else { 0.08 };
        let halo = crate::window_frame::halo(response.rect, green, peak);
        ui.painter().set(under, halo);
    }
    finish_tip(ui, &response, "Run", enabled, tip);
    response.clicked()
}

/// A button that saves: while there is something to save, its icon is yellow
/// with a steady yellow halo behind it (`layout.md`). The halo stays inside
/// the button, since a foot strip or a popup's edge would cut it off.
pub(crate) fn save_button(
    ui: &mut egui::Ui,
    theme: &Theme,
    icon: &ButtonIcon,
    label: &str,
    enabled: bool,
    tip: &str,
) -> bool {
    let under = ui.painter().add(egui::Shape::Noop);
    let yellow = crate::shell::to_egui_color(theme.palette().save_ready);
    let response = icon_row(
        ui,
        RowIcon::Spec(icon.spec()),
        label,
        enabled,
        false,
        yellow,
    );
    if enabled {
        let peak = if response.hovered() { 0.26 } else { 0.18 };
        let halo = crate::window_frame::halo_within(response.rect, yellow, peak);
        ui.painter().set(under, halo);
    }
    finish_tip(ui, &response, label, enabled, tip);
    response.clicked()
}

/// The one record button (`layout.md`): a filled red circle.
pub(crate) fn record_button(ui: &mut egui::Ui, label: &str, enabled: bool, tip: &str) -> bool {
    let icon = ButtonIcon::Painted(ActionIconSpec::Record);
    icon_button_tinted(ui, &icon, label, ui.visuals().error_fg_color, enabled, tip)
}

/// An icon-only button in an already-resolved tint, for callers
/// that hold theme colours as values (the tree's chrome) rather
/// than the theme itself.
pub(crate) fn icon_button_tinted(
    ui: &mut egui::Ui,
    icon: &ButtonIcon,
    label: &str,
    color: egui::Color32,
    enabled: bool,
    tip: &str,
) -> bool {
    let response = icon_row(ui, RowIcon::Spec(icon.spec()), label, enabled, false, color);
    finish_tip(ui, &response, label, enabled, tip);
    response.clicked()
}

/// An icon-only toggle tab: a bare icon button that keeps its
/// frame while `selected`, so the current page, view or editor
/// tab reads at a glance. Its accessible name carries the
/// selected state. `true` when clicked.
pub(crate) fn tab_button(
    ui: &mut egui::Ui,
    icon: &ButtonIcon,
    label: &str,
    selected: bool,
) -> bool {
    toggle_response(ui, icon, label, enabled_color(ui), selected).clicked()
}

/// A group header's switch: a toggle button, or while blocked a
/// disabled one that says why, which gives no response.
pub(crate) fn switch_button(
    ui: &mut egui::Ui,
    switch: &super::list::GroupSwitch,
) -> Option<egui::Response> {
    let color = enabled_color(ui);
    match &switch.blocked {
        Some(why) => {
            icon_button_enabled(ui, &switch.icon, &switch.label, false, why);
            None
        }
        None => Some(toggle_response(
            ui,
            &switch.icon,
            &switch.label,
            color,
            switch.on,
        )),
    }
}

/// The button a popup hangs from, tinted by what it does: it keeps
/// its frame while the popup is `open`, as a tab does while selected.
pub(crate) fn popup_button(
    ui: &mut egui::Ui,
    icon: &ButtonIcon,
    label: &str,
    kind: ButtonKind,
    theme: &Theme,
    open: bool,
) -> egui::Response {
    toggle_response(ui, icon, label, kind.color(ui, theme), open)
}

fn toggle_response(
    ui: &mut egui::Ui,
    icon: &ButtonIcon,
    label: &str,
    color: egui::Color32,
    selected: bool,
) -> egui::Response {
    let row = RowIcon::Spec(icon.spec());
    let response = icon_row(ui, row, label, true, selected, color);
    super::selected(&response, egui::Role::Button, true, selected, label);
    crate::surface::Surface::tooltip(&response).show(ui, |ui| {
        ui.label(label);
    });
    response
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
    let response = icon_row(
        ui,
        RowIcon::Spec(icon.spec()),
        label,
        enabled,
        false,
        enabled_color(ui),
    );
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
    let response = icon_row(
        ui,
        RowIcon::Texture(tex),
        label,
        enabled,
        false,
        enabled_color(ui),
    );
    if enabled {
        crate::surface::Surface::tooltip(&response).show(ui, |ui| {
            ui.label(label);
        });
    }
    response
}

fn enabled_color(ui: &egui::Ui) -> egui::Color32 {
    ui.visuals().text_color()
}

/// The hover tip of an icon button: its label while enabled, its
/// disabled reason (or the label) while disabled.
fn finish_tip(ui: &mut egui::Ui, response: &egui::Response, label: &str, enabled: bool, tip: &str) {
    if enabled {
        crate::surface::Surface::tooltip(response).show(ui, |ui| {
            ui.label(label);
        });
        return;
    }
    let text = if tip.is_empty() { label } else { tip };
    crate::surface::Surface::tooltip_disabled(response).show(ui, |ui| {
        ui.label(text);
    });
}

/// What a button row paints in its icon box: a painted spec, or a
/// texture (a process icon the renderer resolved from its store).
enum RowIcon {
    Spec(ActionIconSpec),
    Texture(egui::TextureId),
}

/// The one button row: a fixed icon box, measured and allocated
/// as one click sense, painted over the button visuals for its
/// state. Bare at rest — no chrome until hover, press, focus,
/// or `selected`.
fn icon_row(
    ui: &mut egui::Ui,
    icon: RowIcon,
    label: &str,
    enabled: bool,
    selected: bool,
    color: egui::Color32,
) -> egui::Response {
    let (response, icon_rect) = button_chrome(ui, enabled, selected);
    let color = if enabled {
        color
    } else {
        ui.visuals().weak_text_color()
    };
    match icon {
        RowIcon::Spec(spec) => paint(ui.painter(), icon_rect, &spec, color),
        RowIcon::Texture(tex) => {
            let uv = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::ONE);
            Pen::new(ui.painter()).image(tex, icon_rect, uv, egui::Color32::WHITE);
        }
    }
    super::labeled(&response, egui::Role::Button, enabled, label);
    response
}

/// The one icon button's box and chrome: allocates the fixed icon
/// box as one click sense, paints the state fill/stroke and the
/// keyboard focus ring over it bare at rest, and returns the
/// response with the icon square inside it. Every icon button —
/// glyph, painted, texture, brand — paints through here, so they
/// cannot drift apart in size or chrome.
fn button_chrome(ui: &mut egui::Ui, enabled: bool, selected: bool) -> (egui::Response, egui::Rect) {
    let spacing = ui.spacing().clone();
    let icon_side = Size::Icon.points();
    let desired = egui::vec2(
        icon_side + spacing.button_padding.x * 2.0,
        icon_side + spacing.button_padding.y * 2.0,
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
    let (fill, stroke) = if !selected && !(enabled && (hovered || down)) {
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
    if response.has_focus() {
        pen.rect_stroke(
            rect.expand(Line::Mark.width()),
            radius,
            visuals.selection.stroke,
            egui::StrokeKind::Outside,
        );
    }
    let icon_rect = egui::Rect::from_min_size(
        rect.min + egui::vec2(spacing.button_padding.x, (rect.height() - icon_side) / 2.0),
        egui::vec2(icon_side, icon_side),
    );
    (response, icon_rect)
}

/// Raster size for the brand textures (displayed at icon size).
const BRAND_PX: u32 = 128;

/// The shield texture for the brand button: the full shield, or
/// with the S knocked out while it animates.
pub(super) fn brand_texture(
    ui: &egui::Ui,
    textures: &mut TextureStore,
    shell: bool,
) -> egui::TextureHandle {
    let (key, name) = if shell {
        (TextureKey::BrandShell, "sqyre-brand-shell")
    } else {
        (TextureKey::BrandShield, "sqyre-brand")
    };
    textures.get_or_load(ui.ctx(), key, name, egui::TextureOptions::LINEAR, || {
        let raster = if shell {
            crate::assets::brand_shell_rgba(BRAND_PX)
        } else {
            crate::assets::app_icon_rgba(BRAND_PX)
        };
        match raster {
            Some((rgba, w, h)) => {
                egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba)
            }
            None => egui::ColorImage::filled([1, 1], egui::Color32::TRANSPARENT),
        }
    })
}

/// The brand button at the toolbar's left end: the Sqyre shield in
/// the one icon box. It opens the command palette — its hover tip
/// says so, its accessible name is the app's name. While a macro
/// runs, the S inside the shield becomes the trace spinner,
/// repainting at the spinner's pace.
pub(crate) fn brand_button(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    theme: &Theme,
    running: bool,
) -> bool {
    let (response, icon_rect) = button_chrome(ui, true, false);
    let tex = brand_texture(ui, textures, running);
    let uv = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::ONE);
    Pen::new(ui.painter()).image(tex.id(), icon_rect, uv, egui::Color32::WHITE);
    if running {
        // The S's region in the shield SVG's shared `0 0 128 128`
        // viewBox (`40.5 20.25 46.75 84`), as fractions of the
        // icon box: the spinner paints into the knocked-out S.
        let s_rect = egui::Rect::from_min_max(
            icon_rect.min
                + egui::vec2(
                    icon_rect.width() * (40.5 / 128.0),
                    icon_rect.height() * (20.25 / 128.0),
                ),
            icon_rect.min
                + egui::vec2(
                    icon_rect.width() * (87.25 / 128.0),
                    icon_rect.height() * (104.25 / 128.0),
                ),
        );
        let accent = crate::shell::to_egui_color(theme.palette().accent);
        super::spinner::paint_trace_spinner(ui, textures, s_rect, accent);
        crate::Repaint::At(super::spinner::SPINNER_TICK).apply(ui.ctx());
    }
    super::labeled(&response, egui::Role::Button, true, "Sqyre");
    crate::surface::Surface::tooltip(&response).show(ui, |ui| {
        ui.label("Command palette (Ctrl+K)");
    });
    response.clicked()
}

impl ButtonIcon {
    fn spec(&self) -> ActionIconSpec {
        match self {
            Self::Glyph(glyph) => ActionIconSpec::Glyph(glyph),
            Self::Painted(spec) => spec.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::icon::glyph;

    #[test]
    fn every_icon_button_is_the_same_size() {
        // Glyph and painted buttons, every kind: one box, so
        // paired buttons in a row align (`layout.md`).
        let ctx = egui::Context::default();
        let theme = Theme::brand();
        let mut sizes = Vec::new();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let color = enabled_color(ui);
            for icon in [
                RowIcon::Spec(ActionIconSpec::Glyph(glyph::TRASH)),
                RowIcon::Spec(ActionIconSpec::MouseDrag),
                RowIcon::Spec(ActionIconSpec::PanelLeft),
            ] {
                for kind in [ButtonKind::Neutral, ButtonKind::Danger, ButtonKind::Create] {
                    let response = icon_row(
                        ui,
                        match &icon {
                            RowIcon::Spec(spec) => RowIcon::Spec(spec.clone()),
                            RowIcon::Texture(tex) => RowIcon::Texture(*tex),
                        },
                        "x",
                        true,
                        false,
                        kind.color(ui, &theme),
                    );
                    let _ = color;
                    sizes.push(response.rect.size());
                }
            }
        })
        .drop_without_applying_deltas();
        assert!(
            sizes.windows(2).all(|w| w[0] == w[1]),
            "all icon buttons share one size: {sizes:?}"
        );
    }

    /// Save glows only while there is something to save, and yellow
    /// whatever the accent colour is.
    #[test]
    fn save_glows_yellow_only_while_it_can_save() {
        let theme = Theme::new(
            sqyre_theme::Palette::new(sqyre_theme::Color::rgb(0, 0, 255)),
            14.0,
            14.0,
            sqyre_theme::Density::Normal,
        );
        let halo_rings = |enabled: bool| {
            let icon = ButtonIcon::Glyph(glyph::FLOPPY_DISK);
            let output = egui::Context::default().run_ui(egui::RawInput::default(), |ui| {
                save_button(ui, &theme, &icon, "Save", enabled, "");
            });
            let mut rings = Vec::new();
            for clipped in &output.shapes {
                if let egui::Shape::Vec(shapes) = &clipped.shape {
                    rings.extend(shapes.iter().filter_map(|shape| match shape {
                        egui::Shape::Rect(ring) => Some(ring.fill),
                        _ => None,
                    }));
                }
            }
            output.drop_without_applying_deltas();
            rings
        };
        assert!(halo_rings(false).is_empty(), "nothing to save");
        let rings = halo_rings(true);
        assert!(!rings.is_empty(), "something to save");
        for ring in rings {
            assert!(ring.r() > ring.b() && ring.g() > ring.b(), "{ring:?}");
        }
    }

    #[test]
    fn kinds_tint_distinctly() {
        let ctx = egui::Context::default();
        let theme = Theme::brand();
        let mut colors = Vec::new();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            for kind in [ButtonKind::Neutral, ButtonKind::Danger, ButtonKind::Create] {
                colors.push(kind.color(ui, &theme));
            }
        })
        .drop_without_applying_deltas();
        assert_ne!(colors[0], colors[1], "danger differs from neutral");
        assert_ne!(colors[0], colors[2], "create differs from neutral");
        assert_ne!(colors[1], colors[2], "danger differs from create");
        assert_eq!(
            colors[2],
            crate::shell::to_egui_color(theme.palette().success),
            "create is the palette's success green"
        );
    }
}
