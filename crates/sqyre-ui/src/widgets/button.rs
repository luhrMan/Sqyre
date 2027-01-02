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
//! palette's success green, a problem mark paints danger red
//! or warning orange, everything else the text colour.
//! Save and Run are their own widgets: Save's icon is yellow
//! while there is something to save, and Run's is green while
//! it can be pressed. The tint is part of the one widget, so
//! call sites cannot pick a presentation of their own.

use sqyre_theme::{Color, Line, Radius, Size, Theme};

use super::count::CountBubble;
use super::drawn::{Pen, Points};
use super::icon::{paint, ActionIconSpec};
use super::texture::{TextureKey, TextureStore};

/// What a button does, as its tint (`layout.md`): red destroys
/// or clears, or marks an error; green adds or creates; orange
/// marks a warning; neutral everything else (run, save, cancel,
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
    /// A warning: the palette's warning orange.
    Warning,
}

impl ButtonKind {
    pub(crate) fn color(self, ui: &egui::Ui, theme: &Theme) -> egui::Color32 {
        match self {
            Self::Neutral => ui.visuals().text_color(),
            Self::Danger => ui.visuals().error_fg_color,
            Self::Create => crate::shell::to_egui_color(theme.palette().success),
            Self::Warning => crate::shell::to_egui_color(theme.palette().warning),
        }
    }
}

/// A neutral icon-only button; `true` when clicked this frame.
pub(crate) fn icon_button(ui: &mut egui::Ui, icon: &ActionIconSpec, label: &str) -> bool {
    icon_button_enabled(ui, icon, label, true, "")
}

/// A neutral icon-only button with an enabled state; `tip` is the
/// disabled reason, or the label itself when empty.
pub(crate) fn icon_button_enabled(
    ui: &mut egui::Ui,
    icon: &ActionIconSpec,
    label: &str,
    enabled: bool,
    tip: &str,
) -> bool {
    icon_button_tinted(ui, icon, label, enabled_color(ui), enabled, tip)
}

/// An icon-only button tinted by what it does, whose hover tip is `tip`,
/// enabled or not;
/// `label` stays its accessible name.
pub(crate) fn icon_button_tipped(
    ui: &mut egui::Ui,
    icon: &ActionIconSpec,
    label: &str,
    kind: ButtonKind,
    theme: &Theme,
    enabled: bool,
    tip: &str,
) -> egui::Response {
    let icon = RowIcon::Spec(icon.clone());
    let color = kind.color(ui, theme);
    let response = icon_row(ui, icon, label, enabled, false, color);
    finish_tip(ui, &response, tip, enabled, "");
    response
}

/// An icon-only button tinted by what it does, with an enabled
/// state; `tip` is the disabled reason, or the label itself
/// when empty.
pub(crate) fn icon_button_kind(
    ui: &mut egui::Ui,
    icon: &ActionIconSpec,
    label: &str,
    kind: ButtonKind,
    theme: &Theme,
    enabled: bool,
    tip: &str,
) -> bool {
    icon_button_tinted(ui, icon, label, kind.color(ui, theme), enabled, tip)
}

/// A button over a preview: its glyph, its accessible name and tooltip,
/// and what a click asks for.
pub(super) struct PreviewButton {
    pub(super) glyph: &'static str,
    pub(super) label: String,
    pub(super) intent: crate::Intent,
}

/// A preview's own buttons, in a row ending at the top right corner of
/// `picture`: bare glyphs with no frame or fill, edged so they read on a
/// light or a dark picture; hovered or focused, only the colour changes
/// (`layout.md`). Each takes the pointer from the picture under it, a
/// drag too.
pub(super) fn preview_buttons<const N: usize>(
    ui: &mut egui::Ui,
    theme: &Theme,
    under: egui::Id,
    picture: egui::Rect,
    intents: &mut Vec<crate::Intent>,
    buttons: [Option<PreviewButton>; N],
) {
    let side = icon_button_size(ui);
    let shown: Vec<PreviewButton> = buttons.into_iter().flatten().collect();
    let left = picture.right() - side.x * shown.len() as f32;
    for (at, button) in shown.into_iter().enumerate() {
        let corner = egui::pos2(left + side.x * at as f32, picture.top());
        let rect = egui::Rect::from_min_size(corner, side);
        let id = under.with(("preview-button", &button.label));
        let response = ui.interact(rect, id, egui::Sense::click_and_drag());
        let palette = theme.palette();
        let color = if response.hovered() || response.has_focus() {
            palette.parts.selection
        } else {
            palette.text_strong
        };
        let icon = ActionIconSpec::Glyph(button.glyph);
        let square = egui::Vec2::splat(Size::ButtonIcon.points());
        let glyph = egui::Rect::from_center_size(rect.center(), square);
        let edge = Line::Hairline.width();
        let shadow = crate::shell::to_egui_color(palette.capture_underlay);
        for x in [-edge, 0.0, edge] {
            for y in [-edge, 0.0, edge] {
                let glyph = glyph.translate(egui::vec2(x, y));
                paint(ui.painter(), glyph, &icon, shadow);
            }
        }
        let color = crate::shell::to_egui_color(color);
        paint(ui.painter(), glyph, &icon, color);
        super::labeled(&response, egui::Role::Button, true, &button.label);
        crate::surface::tip(ui, &response, &button.label);
        if response.clicked() {
            intents.push(button.intent);
        }
    }
}

/// Run: green while it can be pressed (`layout.md`).
pub(crate) fn run_button(ui: &mut egui::Ui, theme: &Theme, enabled: bool, tip: &str) -> bool {
    let icon = ActionIconSpec::Glyph(super::icon::glyph::PLAY);
    let color = crate::shell::to_egui_color(theme.palette().run_start);
    icon_button_tinted(ui, &icon, "Run", color, enabled, tip)
}

/// A button that saves: while there is something to save, its icon is yellow
/// with a steady yellow halo behind it (`layout.md`). The halo stays inside
/// the button, since a foot strip or a popup's edge would cut it off.
pub(crate) fn save_button(
    ui: &mut egui::Ui,
    theme: &Theme,
    icon: &ActionIconSpec,
    label: &str,
    enabled: bool,
    tip: &str,
) -> bool {
    let under = ui.painter().add(egui::Shape::Noop);
    let yellow = crate::shell::to_egui_color(theme.palette().save_ready);
    let response = icon_row(
        ui,
        RowIcon::Spec(icon.clone()),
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
    let icon = ActionIconSpec::Record;
    icon_button_tinted(ui, &icon, label, ui.visuals().error_fg_color, enabled, tip)
}

/// An icon-only button in an already-resolved tint.
fn icon_button_tinted(
    ui: &mut egui::Ui,
    icon: &ActionIconSpec,
    label: &str,
    color: egui::Color32,
    enabled: bool,
    tip: &str,
) -> bool {
    let response = icon_row(
        ui,
        RowIcon::Spec(icon.clone()),
        label,
        enabled,
        false,
        color,
    );
    finish_tip(ui, &response, label, enabled, tip);
    response.clicked()
}

/// An icon-only toggle tab: a bare icon button that keeps its
/// frame while `selected`, so the current page, view or editor
/// tab reads at a glance. Its accessible name carries the
/// selected state. `true` when clicked.
pub(crate) fn tab_button(
    ui: &mut egui::Ui,
    icon: &ActionIconSpec,
    label: &str,
    selected: bool,
) -> bool {
    toggle_response(
        ui,
        RowIcon::Spec(icon.clone()),
        label,
        enabled_color(ui),
        selected,
    )
    .clicked()
}

/// [`tab_button`] in a row that scrolls: the row scrolls to it once
/// when it becomes the selected one, then stays where it is turned. A
/// `count` of what the tab holds stands in a bubble on its corner.
pub(crate) fn scrolled_tab_button(
    ui: &mut egui::Ui,
    theme: &Theme,
    icon: &ActionIconSpec,
    label: &str,
    selected: bool,
    count: Option<usize>,
) -> bool {
    let response = toggle_response(
        ui,
        RowIcon::Spec(icon.clone()),
        label,
        enabled_color(ui),
        selected,
    );
    if let Some(count) = count {
        corner_count(ui, theme, &response, count);
    }
    if selected {
        let key = ui.make_persistent_id("shown-tab");
        let shown: Option<egui::Id> = super::temp::temp_state(ui.ctx(), key);
        if shown != Some(response.id) {
            response.scroll_to_me(None);
            super::temp::set_temp_state(ui.ctx(), key, Some(response.id));
        }
    }
    response.clicked()
}

/// Paint `count` in its bubble over the top right corner of `button`, and
/// tell it to a screen reader after the button's name.
fn corner_count(ui: &egui::Ui, theme: &Theme, button: &egui::Response, count: usize) {
    CountBubble::new(ui, theme, count).over_button(ui, button.rect);
    ui.ctx().accesskit_node_builder(button.id, |node| {
        node.set_description(count.to_string());
    });
}

/// A button that keeps its frame while `selected`, its glyph in `color`: a
/// tab, or what a popup hangs from while that is open.
pub(crate) fn toggle_response(
    ui: &mut egui::Ui,
    icon: RowIcon,
    label: &str,
    color: egui::Color32,
    selected: bool,
) -> egui::Response {
    framed_toggle(ui, icon, label, color, selected, true, label)
}

/// A [`toggle_response`] that switches something, in the accent while it is
/// `on`. While it is `blocked` it cannot be pressed, and its tip says why.
pub(crate) fn switch_response(
    ui: &mut egui::Ui,
    icon: RowIcon,
    label: &str,
    theme: &Theme,
    on: bool,
    blocked: Option<&str>,
) -> egui::Response {
    let color = on_color(ui, theme, on);
    let tip = match blocked {
        Some(why) => format!("{label}\n{why}"),
        None => label.to_owned(),
    };
    framed_toggle(ui, icon, label, color, on, blocked.is_none(), &tip)
}

/// What [`toggle_response`] and [`switch_response`] show.
fn framed_toggle(
    ui: &mut egui::Ui,
    icon: RowIcon,
    label: &str,
    color: egui::Color32,
    selected: bool,
    enabled: bool,
    tip: &str,
) -> egui::Response {
    let response = icon_row(ui, icon, label, enabled, selected, color);
    super::selected(&response, egui::Role::Button, enabled, selected, label);
    crate::surface::tip(ui, &response, tip);
    response
}

/// An icon-only button's response, for callers that anchor a popup on
/// it (the picker slot) or show a texture instead of a glyph (a process
/// icon). The label is its accessible name and hover tip.
pub(crate) fn icon_response(ui: &mut egui::Ui, icon: RowIcon, label: &str) -> egui::Response {
    let response = icon_row(ui, icon, label, true, false, enabled_color(ui));
    crate::surface::tip(ui, &response, label);
    response
}

fn enabled_color(ui: &egui::Ui) -> egui::Color32 {
    ui.visuals().text_color()
}

/// The colour of a button's glyph: the accent while what it sets is `on`.
pub(crate) fn on_color(ui: &egui::Ui, theme: &Theme, on: bool) -> egui::Color32 {
    if on {
        crate::shell::to_egui_color(theme.palette().accent)
    } else {
        enabled_color(ui)
    }
}

/// The hover tip of an icon button: its label while enabled, its
/// disabled reason (or the label) while disabled.
fn finish_tip(ui: &mut egui::Ui, response: &egui::Response, label: &str, enabled: bool, tip: &str) {
    let text = if enabled || tip.is_empty() {
        label
    } else {
        tip
    };
    crate::surface::tip(ui, response, text);
}

/// What a button row paints in its icon box: a painted spec, a
/// texture (a process icon the renderer resolved from its store), or a
/// colour a field holds.
pub(crate) enum RowIcon {
    Spec(ActionIconSpec),
    Texture(egui::TextureId),
    Swatch(egui::Color32),
}

impl RowIcon {
    /// Paint it into `rect`, a glyph in `color`, an image at its own
    /// proportions.
    pub(crate) fn paint(&self, ui: &egui::Ui, rect: egui::Rect, color: egui::Color32) {
        match self {
            Self::Spec(spec) => paint(ui.painter(), rect, spec, color),
            Self::Texture(tex) => super::icon::paint_texture_icon(ui, *tex, rect),
            Self::Swatch(fill) => {
                let pen = Pen::new(ui.painter());
                // Edged in the icon colour: the fill may be the panel's own.
                let edge = pen.stroke(Points::from(Line::Hairline), color);
                let radius = Points::from(Radius::Xs);
                pen.rect(rect, radius, *fill, edge, egui::StrokeKind::Inside);
            }
        }
    }
}

impl From<&'static str> for RowIcon {
    fn from(glyph: &'static str) -> Self {
        Self::Spec(ActionIconSpec::Glyph(glyph))
    }
}

/// The Programs glyph is a program's with no saved icon (`lists.md`).
impl From<super::icon_grid::ShownIcon> for RowIcon {
    fn from(shown: super::icon_grid::ShownIcon) -> Self {
        match shown {
            super::icon_grid::ShownIcon::Texture(tex) => Self::Texture(tex),
            super::icon_grid::ShownIcon::ProgramsGlyph => {
                Self::from(super::icon::glyph::APP_WINDOW)
            }
        }
    }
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
    let padding = icon_button_padding(ui);
    let (response, icon_rect) = button_chrome(ui, Size::ButtonIcon, padding, enabled, selected);
    // What is on shows so, whether or not it can be pressed.
    let color = if enabled || selected {
        color
    } else {
        ui.visuals().weak_text_color()
    };
    icon.paint(ui, icon_rect, color);
    super::labeled(&response, egui::Role::Button, enabled, label);
    response
}

/// The padding around an icon button's icon: the density's gap,
/// smaller by as much as the icon is than a list's or a field's.
fn icon_button_padding(ui: &egui::Ui) -> egui::Vec2 {
    ui.spacing().button_padding * (Size::ButtonIcon.points() / Size::Icon.points())
}

/// The one size of an icon button's box.
pub(super) fn icon_button_size(ui: &egui::Ui) -> egui::Vec2 {
    egui::Vec2::splat(Size::ButtonIcon.points()) + icon_button_padding(ui) * 2.0
}

/// An icon button's box and chrome: allocates the `icon` square
/// and the `padding` around it as one click sense, paints the state fill/stroke and the
/// keyboard focus ring over it bare at rest, and returns the
/// response with the icon square inside it. Every icon button —
/// glyph, painted, texture, brand — paints through here, so they
/// cannot drift apart in chrome; only the brand's icon is larger.
pub(super) fn button_chrome(
    ui: &mut egui::Ui,
    icon: Size,
    padding: egui::Vec2,
    enabled: bool,
    selected: bool,
) -> (egui::Response, egui::Rect) {
    let icon_size = egui::Vec2::splat(icon.points());
    let response = button_box(ui, icon_size + padding * 2.0, enabled, selected);
    let icon_rect = egui::Rect::from_center_size(response.rect.center(), icon_size);
    (response, icon_rect)
}

/// Allocate a box of `size` that senses a click, with a button's fill,
/// frame and focus ring: bare until it is hovered, pressed, focused or
/// `selected`.
pub(super) fn button_box(
    ui: &mut egui::Ui,
    size: egui::Vec2,
    enabled: bool,
    selected: bool,
) -> egui::Response {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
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
    response
}

/// Raster size for the brand textures (displayed at [`Size::BrandIcon`]).
const BRAND_PX: u32 = 128;

/// The shield drawn in `accent`: the full shield, or with the S
/// knocked out while it animates.
fn brand_image(shell: bool, accent: Color) -> egui::ColorImage {
    let raster = if shell {
        sqyre_theme::app_icon::brand_shell_rgba(BRAND_PX, accent)
    } else {
        sqyre_theme::app_icon::app_icon_rgba(BRAND_PX, accent)
    };
    match raster {
        Some((rgba, w, h)) => {
            egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba)
        }
        None => egui::ColorImage::filled([1, 1], egui::Color32::TRANSPARENT),
    }
}

/// The shield texture for the brand button: the full shield, or
/// with the S knocked out while it animates. The S and outline
/// follow the accent, and are drawn again when it changes.
pub(super) fn brand_texture(
    ui: &egui::Ui,
    textures: &mut TextureStore,
    theme: &Theme,
    shell: bool,
) -> egui::TextureHandle {
    let accent = theme.palette().parts.toolbar_shield;
    if textures.brand_accent() != Some(accent) {
        let options = egui::TextureOptions::LINEAR;
        let _ = textures.replace(
            ui.ctx(),
            TextureKey::BrandShield,
            "sqyre-brand",
            options,
            brand_image(false, accent),
        );
        let _ = textures.replace(
            ui.ctx(),
            TextureKey::BrandShell,
            "sqyre-brand-shell",
            options,
            brand_image(true, accent),
        );
        textures.set_brand_accent(accent);
    }
    let (key, name) = if shell {
        (TextureKey::BrandShell, "sqyre-brand-shell")
    } else {
        (TextureKey::BrandShield, "sqyre-brand")
    };
    textures.get_or_load(ui.ctx(), key, name, egui::TextureOptions::LINEAR, || {
        brand_image(shell, accent)
    })
}

/// The brand button at the toolbar's left end: the Sqyre shield,
/// larger than any other button's icon. It opens the command palette — its hover tip
/// says so, its accessible name is the app's name. While the macro
/// named `running` runs, it stops that run, as its name and tip say, and
/// the S inside the shield becomes the trace spinner, repainting at the
/// spinner's pace.
pub(crate) fn brand_button(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    theme: &Theme,
    running: Option<&str>,
) -> bool {
    let padding = ui.spacing().button_padding;
    let (response, icon_rect) = button_chrome(ui, Size::BrandIcon, padding, true, false);
    let tex = brand_texture(ui, textures, theme, running.is_some());
    let uv = super::image_view::full_uv();
    Pen::new(ui.painter()).image(tex.id(), icon_rect, uv, egui::Color32::WHITE);
    if running.is_some() {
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
        super::spinner::spin_in(ui, textures, theme, s_rect);
    }
    let stop = running.map(|name| format!("Stop {name}"));
    let (label, tip) = match &stop {
        Some(stop) => (stop.as_str(), stop.as_str()),
        None => ("Sqyre", "Command palette (Ctrl+K)"),
    };
    super::labeled(&response, egui::Role::Button, true, label);
    crate::surface::tip(ui, &response, tip);
    response.clicked()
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
                RowIcon::Spec(ActionIconSpec::PanelRight),
            ] {
                for kind in [
                    ButtonKind::Neutral,
                    ButtonKind::Danger,
                    ButtonKind::Create,
                    ButtonKind::Warning,
                ] {
                    let response = icon_row(
                        ui,
                        match &icon {
                            RowIcon::Spec(spec) => RowIcon::Spec(spec.clone()),
                            RowIcon::Texture(tex) => RowIcon::Texture(*tex),
                            RowIcon::Swatch(fill) => RowIcon::Swatch(*fill),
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

    /// An icon button is three quarters of a control's height at every
    /// spacing density, and the brand button is larger than a control.
    #[test]
    fn buttons_are_smaller_than_a_control_and_the_brand_is_larger() {
        for density in [
            sqyre_theme::Density::Compact,
            sqyre_theme::Density::Normal,
            sqyre_theme::Density::Spacious,
        ] {
            let theme = Theme::new(sqyre_theme::Palette::brand(), 14.0, 0.0, density);
            let ctx = egui::Context::default();
            crate::shell::install(&ctx, &theme);
            let mut textures = TextureStore::default();
            let mut measured = None;
            ctx.run_ui(egui::RawInput::default(), |ui| {
                let control = ui.spacing().interact_size.y;
                let icon = RowIcon::from(glyph::TRASH);
                let button = icon_response(ui, icon, "x").rect.size();
                let brand = ui
                    .scope(|ui| brand_button(ui, &mut textures, &theme, None))
                    .response
                    .rect
                    .size();
                measured = Some((control, button, brand));
            })
            .drop_without_applying_deltas();
            let (control, button, brand) = measured.expect("one frame ran");
            let near = |a: f32, b: f32| (a - b).abs() < 0.1;
            assert!(
                near(button.x, control * 0.75) && near(button.y, control * 0.75),
                "{density:?}: button {button:?}, control {control}"
            );
            let larger = control + Size::BrandIcon.points() - Size::Icon.points();
            assert!(near(brand.y, larger), "{density:?}: brand {brand:?}");
        }
    }

    /// The shield's S and outline follow the accent, including when it
    /// changes after the first draw.
    #[test]
    fn the_shield_follows_the_accent() {
        let ctx = egui::Context::default();
        let mut textures = TextureStore::default();
        let gold = Theme::brand();
        let blue = Theme::with_accent(Color::rgb(40, 90, 230));
        let mut ids = None;
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let first = brand_texture(ui, &mut textures, &gold, false).id();
            let shell = brand_texture(ui, &mut textures, &gold, true).id();
            ids = Some((first, shell));
        })
        .drop_without_applying_deltas();
        assert_eq!(textures.brand_accent(), Some(gold.palette().accent));
        let (first, shell) = ids.expect("one frame ran");
        ctx.run_ui(egui::RawInput::default(), |ui| {
            assert_eq!(brand_texture(ui, &mut textures, &blue, false).id(), first);
            assert_eq!(brand_texture(ui, &mut textures, &blue, true).id(), shell);
        })
        .drop_without_applying_deltas();
        assert_eq!(textures.brand_accent(), Some(blue.palette().accent));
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
            let icon = ActionIconSpec::Glyph(glyph::FLOPPY_DISK);
            let output = egui::Context::default().run_ui(egui::RawInput::default(), |ui| {
                save_button(ui, &theme, &icon, "Save", enabled, "");
            });
            let fills = crate::test::fills(&output.shapes).into_iter();
            let rings: Vec<_> = fills.map(|(_, fill)| fill).collect();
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

    /// Run's play icon is green while it can be pressed, and gray while
    /// it cannot (`layout.md`).
    #[test]
    fn run_is_green_only_while_it_can_run() {
        let theme = Theme::brand();
        let icon_colors = |enabled: bool| {
            let output = egui::Context::default().run_ui(egui::RawInput::default(), |ui| {
                run_button(ui, &theme, enabled, "");
            });
            let mut colors = Vec::new();
            fn walk(shape: &egui::Shape, colors: &mut Vec<egui::Color32>) {
                match shape {
                    egui::Shape::Vec(shapes) => {
                        for shape in shapes {
                            walk(shape, colors);
                        }
                    }
                    egui::Shape::Mesh(mesh) => {
                        colors.extend(mesh.vertices.iter().map(|vertex| vertex.color));
                    }
                    egui::Shape::Text(text) => colors.push(text.fallback_color),
                    egui::Shape::Rect(_)
                    | egui::Shape::Circle(_)
                    | egui::Shape::Ellipse(_)
                    | egui::Shape::LineSegment { .. }
                    | egui::Shape::Path(_)
                    | egui::Shape::QuadraticBezier(_)
                    | egui::Shape::CubicBezier(_)
                    | egui::Shape::Callback(_)
                    | egui::Shape::Band(_)
                    | egui::Shape::Clear(_)
                    | egui::Shape::Noop => {}
                }
            }
            for clipped in &output.shapes {
                walk(&clipped.shape, &mut colors);
            }
            output.drop_without_applying_deltas();
            colors
        };
        let green = crate::shell::to_egui_color(theme.palette().run_start);
        let enabled = icon_colors(true);
        assert!(enabled.contains(&green), "Run can be pressed: {enabled:?}");
        let disabled = icon_colors(false);
        assert!(
            !disabled.contains(&green),
            "Run cannot be pressed: {disabled:?}"
        );
        assert!(
            disabled
                .iter()
                .any(|color| color.r() == color.g() && color.g() == color.b()),
            "disabled Run is gray: {disabled:?}"
        );
    }

    #[test]
    fn kinds_tint_distinctly() {
        let ctx = egui::Context::default();
        let theme = Theme::brand();
        let mut colors = Vec::new();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            for kind in [
                ButtonKind::Neutral,
                ButtonKind::Danger,
                ButtonKind::Create,
                ButtonKind::Warning,
            ] {
                colors.push(kind.color(ui, &theme));
            }
        })
        .drop_without_applying_deltas();
        assert_ne!(colors[0], colors[1], "danger differs from neutral");
        assert_ne!(colors[0], colors[2], "create differs from neutral");
        assert_ne!(colors[0], colors[3], "warning differs from neutral");
        assert_ne!(colors[1], colors[2], "danger differs from create");
        assert_ne!(colors[1], colors[3], "danger differs from warning");
        assert_ne!(colors[2], colors[3], "create differs from warning");
        assert_eq!(
            colors[2],
            crate::shell::to_egui_color(theme.palette().success),
            "create is the palette's success green"
        );
        assert_eq!(
            colors[3],
            crate::shell::to_egui_color(theme.palette().warning),
            "warning is the palette's warning orange"
        );
    }
}
