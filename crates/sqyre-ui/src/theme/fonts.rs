//! Fonts and appearance setup: Phosphor icon families, Hack fallback, zoom,
//! accent, and text-style sizes from the persisted [`UiLayout`].

use sqyre_persist::{UiFontFamily, UiLayout, DEFAULT_UI_SCALE};

/// Font family name of the Phosphor (regular) glyphs used by overlay buttons
/// and the command palette.
pub(crate) const PHOSPHOR_FAMILY: &str = "phosphor";

/// Font for painting Phosphor catalog glyphs.
pub(crate) fn glyph_font_id(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name(PHOSPHOR_FAMILY.into()))
}

/// Ensure Hack is in the proportional fallback chain so geometric/arrow
/// symbols (e.g. ➔ ◫) are available — egui's default omits Hack there.
/// Also registers Phosphor for overlay button icons.
///
/// `UiFontFamily::Monospace` moves Hack to the front of the proportional
/// family so all UI text renders mono; `Standard` keeps it as a fallback.
/// Rebuilt from `FontDefinitions::default()` every call, so switching the
/// family just re-runs this.
pub fn install_fonts(ctx: &egui::Context, family: UiFontFamily) {
    let mut fonts = egui::FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    // Fill variant as a named family so outline vs filled icons can coexist
    // (same codepoints; Proportional keeps Regular).
    egui_phosphor::add_font_bytes_as_family(
        &mut fonts,
        crate::widgets::PHOSPHOR_FILL_FAMILY,
        egui_phosphor::Variant::Fill.font_bytes(),
    );
    if fonts.font_data.contains_key(PHOSPHOR_FAMILY) {
        fonts.families.insert(
            egui::FontFamily::Name(PHOSPHOR_FAMILY.into()),
            vec![PHOSPHOR_FAMILY.to_owned()],
        );
    }
    if let Some(prop) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        if !prop.iter().any(|n| n == "Hack") {
            // After Ubuntu (UI text), before emoji fallbacks; first overall
            // when the whole UI renders monospace.
            let insert_at = if family == UiFontFamily::Monospace {
                0
            } else {
                prop.iter()
                    .position(|n| n == "Ubuntu-Light")
                    .map(|i| i + 1)
                    .unwrap_or(0)
            };
            prop.insert(insert_at, "Hack".to_owned());
        }
    }
    ctx.set_fonts(fonts);
}

/// Apply UI appearance prefs to the egui context: zoom, accent, fonts, visuals, text sizes.
pub fn apply_appearance(ctx: &egui::Context, ui: &UiLayout) {
    let scale = if ui.ui_scale > 0.0 {
        ui.ui_scale
    } else {
        DEFAULT_UI_SCALE
    };
    // Ctrl+`+`/`-`/`0` edit `ui_scale` via `handle_zoom_keys`; egui's
    // built-in keyboard zoom would bypass the persisted setting.
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
    // Multiplies the OS scale (monitor DPI, Android density, browser pixel ratio).
    ctx.set_zoom_factor(scale);

    // Accent feeds `theme::apply` visuals and every `theme::tokens().accent` draw.
    super::set_accent(
        sqyre_domain::parse_hex_color(ui.accent_color.trim()).map(|[r, g, b, _]| [r, g, b]),
    );
    install_fonts(ctx, ui.ui_font_family);
    super::apply(ctx);

    let mut style = (*ctx.global_style()).clone();
    let base = ui.ui_font_size.max(10) as f32;
    let mono_base = if ui.mono_font_size > 0 {
        ui.mono_font_size.max(8) as f32
    } else {
        base
    };
    use egui::TextStyle;
    style.text_styles.insert(
        TextStyle::Small,
        egui::FontId::proportional((base * 0.85).round()),
    );
    style
        .text_styles
        .insert(TextStyle::Body, egui::FontId::proportional(base));
    style
        .text_styles
        .insert(TextStyle::Button, egui::FontId::proportional(base));
    // Heading also sizes the window title bar (egui allocates its buttons
    // at the Heading row height), so a modest multiplier keeps dialogs slim.
    style.text_styles.insert(
        TextStyle::Heading,
        egui::FontId::proportional((base * 1.15).round()),
    );
    style
        .text_styles
        .insert(TextStyle::Monospace, egui::FontId::monospace(mono_base));
    // Spacing customs removed; egui owns scroll style, margins, spacing.
    ctx.set_global_style(style);
}
