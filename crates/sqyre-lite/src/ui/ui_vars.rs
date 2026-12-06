//! Single home for sqyre-lite UI variables + egui theme application.
//!
//! Every sqyre-lite constant that tunes layout, spacing, labels, icons, or
//! theming lives here; no other module defines UI variables. `apply_theme`
//! applies the egui `Style`/`Visuals` side (fonts + [`BUTTON_FRAME`](crate::ui::theme::BUTTON_FRAME)). The
//! per-widget constructors still pass `.frame(false)` explicitly so a caller
//! on a bare `egui::Context` gets the same no-background buttons.

use eframe::egui;
use egui::scroll_area::DragScroll;

// --- Scrolling ------------------------------------------------------------

/// Sqyre default for every [`egui::ScrollArea`]: allow click-drag scrolling.
pub const DEFAULT_DRAG_SCROLL: DragScroll = DragScroll::Always;

// --- Side panels ----------------------------------------------------------

/// Side-panel width floor as a fraction of window width (20%).
pub const PANEL_MIN_FRAC: f32 = 0.20;
/// Side-panel width ceiling as a fraction of window width (45%).
pub const PANEL_MAX_FRAC: f32 = 0.45;

// --- Toolbar / panel-toggle labels + icons --------------------------------

/// Hover text + accessibility name for the left-panel collapse control.
pub const COLLAPSE_LEFT_TIP: &str = "Collapse left panel";
/// Hover text + accessibility name for the left-panel expand control.
pub const EXPAND_LEFT_TIP: &str = "Expand left panel";
/// Hover text + accessibility name for the right-panel collapse control.
pub const COLLAPSE_RIGHT_TIP: &str = "Collapse right panel";
/// Hover text + accessibility name for the right-panel expand control.
pub const EXPAND_RIGHT_TIP: &str = "Expand right panel";

/// egui-phosphor glyph: collapse the left panel (caret pointing left).
pub const COLLAPSE_LEFT_ICON: &str = egui_phosphor::regular::CARET_LEFT;
/// egui-phosphor glyph: expand the left panel (caret pointing right).
pub const EXPAND_LEFT_ICON: &str = egui_phosphor::regular::CARET_RIGHT;
/// egui-phosphor glyph: collapse the right panel (caret pointing right).
pub const COLLAPSE_RIGHT_ICON: &str = egui_phosphor::regular::CARET_RIGHT;
/// egui-phosphor glyph: expand the right panel (caret pointing left).
pub const EXPAND_RIGHT_ICON: &str = egui_phosphor::regular::CARET_LEFT;

// --- Navigation -----------------------------------------------------------

/// egui-phosphor back icon.
pub const BACK_ICON: &str = egui_phosphor::regular::ARROW_LEFT;
/// Default nav-button icon.
pub const NAV_ICON: &str = egui_phosphor::regular::CIRCLE;

// --- Brand ----------------------------------------------------------------

/// Embedded Sqyre shield brand icon (SVG; rasterized once to RGBA).
pub const BRAND_ICON: &[u8] = include_bytes!("../../assets/sqyre.svg");
/// Rendered size (points) of the brand icon.
pub const BRAND_ICON_SIZE: f32 = 36.0;
/// Accessibility name for the brand icon.
pub const BRAND_LABEL: &str = "Sqyre";
/// egui texture-cache key for the decoded brand icon.
pub const BRAND_TEXTURE_KEY: &str = "sqyre-lite-brand";

// --- Spacing --------------------------------------------------------------
// ONE singular value. No custom spacing consts. `apply_theme` applies it once.

/// **Single global spacing unit** (points). Set once; `apply_theme ->
/// apply_unit` applies it to `egui::Style.spacing`. No custom margin/stroke/
/// padding knobs. NOT a literal one-scalar (egui separates `Spacing`, `Margin`,
/// `Stroke`, `Visuals`, `SeparatorStyle`).
pub const UI_UNIT: f32 = 20.0;

// --- Paired fields --------------------------------------------------------

/// Semantic icon for a Name field (stands in for a text label).
pub const NAME_ICON: &str = egui_phosphor::regular::TEXT_T;
/// Field name shown on hover + as accessible name for a Name field.
pub const NAME_LABEL: &str = "Name";

// --- egui theme -----------------------------------------------------------

/// Apply sqyre-lite's egui `Style`/`Visuals` and fonts to `ctx`.
/// Idempotent; call once at startup. Does not change layout constants above.
pub fn apply_theme(ctx: &egui::Context) {
    // Register egui-phosphor (Regular) for nav-button + panel-toggle icons.
    let mut fonts = egui::FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    ctx.set_fonts(fonts);
    // Sqyre dark + accent borders/accents.
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, crate::ui::theme::sqyre_dark_visuals());
    ctx.all_styles_mut(|style| {
        style.visuals.button_frame = crate::ui::theme::BUTTON_FRAME;
        apply_unit(style, UI_UNIT);
    });
}

/// Apply singular `UI_UNIT` spacing to `egui::Style.spacing`. No custom knobs.
/// `egui::Margin` (`i8`) derived from `f32` `unit`. `SeparatorStyle` not settable.
pub fn apply_unit(style: &mut egui::Style, unit: f32) {
    let padded = egui::Vec2::splat(unit);
    let margin = unit as i8;
    style.spacing.item_spacing = padded;
    style.spacing.button_padding = padded;
    style.spacing.window_margin = egui::Margin::same(margin);
    style.spacing.menu_margin = egui::Margin::same(margin);
    style.spacing.indent = unit;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_theme_sets_global_spacing_from_ui_unit() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let spacing = ctx.style_of(egui::Theme::Dark).spacing.clone();
        assert_eq!(
            spacing.item_spacing,
            egui::Vec2::splat(UI_UNIT),
            "apply_theme -> apply_unit sets global Spacing::item_spacing from UI_UNIT"
        );
        assert_eq!(spacing.button_padding, egui::Vec2::splat(UI_UNIT));
        assert_eq!(spacing.window_margin, egui::Margin::same(UI_UNIT as i8));
    }

    #[test]
    fn apply_theme_applies_sqyre_visuals_and_frameless_buttons() {
        let ctx = egui::Context::default();
        apply_theme(&ctx);
        let accent = crate::ui::theme::accent();
        let style = ctx.style_of(egui::Theme::Dark);
        assert!(!style.visuals.button_frame);
        assert_eq!(style.visuals.hyperlink_color, accent);
        assert_eq!(style.visuals.window_stroke.color, accent);
    }
}
