//! The Settings page: its sections and search, saving settings when they
//! settle, and the problems of unusable values.

pub(crate) mod action_defaults;
pub(crate) mod permissions;
#[cfg(test)]
mod tests;

use sqyre_persist::{Settings, UiSettings};
use sqyre_theme::{Palette, Theme};
use sqyre_ui::{name_matches, Path, Segment, ZoomPress};

use crate::core::Core;
use crate::view::settings::SettingsSection;
use crate::SqyreApp;

/// Whether the desktop draws the window's title bar.
#[cfg(not(target_os = "android"))]
fn decorations(ui: &UiSettings) -> bool {
    ui.window_decorations
}

/// A phone has none to turn off.
#[cfg(target_os = "android")]
fn decorations(_: &UiSettings) -> bool {
    true
}

/// Give the bridges the settings' panic key, but only when it changed:
/// settings reach runtime objects on change, never per frame.
pub(crate) fn push_panic_key(core: &Core) {
    let effective = core.settings.value.runtime.panic_key_effective();
    let used = &core.platform.bridges.panic_key;
    if used.get() != effective {
        used.set(effective);
    }
}

/// Write the diagnostic log while its setting is on; off, the
/// environment still decides.
pub(crate) fn sync_disk_logging(settings: &Settings) {
    let on = settings.runtime.diagnostic_logging;
    sqyre_ports::diag::set_disk_logging(on.then_some(true));
}

/// The app's look, built from the persisted appearance preferences:
/// font sizes clamped at this point of use, the accent colour when
/// it parses, else the brand palette.
pub(crate) fn theme(ui: &UiSettings) -> Theme {
    use sqyre_persist::settings::bounds;
    let colour = |hex: &str| {
        let [r, g, b, _] = sqyre_domain::parse_hex_color(hex.trim())?;
        Some(sqyre_theme::Color::rgb(r, g, b))
    };
    let mut palette = colour(&ui.accent_color).map_or_else(Palette::brand, Palette::new);
    let own = &ui.action_colors;
    let fills = &mut palette.action_pastels;
    for (fill, hex) in [
        (&mut fills.mouse_keyboard, &own.mouse_keyboard),
        (&mut fills.detection, &own.detection),
        (&mut fills.variables, &own.variables),
        (&mut fills.control_flow, &own.control_flow),
        (&mut fills.wait, &own.wait),
        (&mut fills.miscellaneous, &own.miscellaneous),
    ] {
        *fill = colour(hex).unwrap_or(*fill);
    }
    let base = bounds::UI_FONT_SIZE.clamp(ui.ui_font_size) as f32;
    let mono = bounds::MONO_FONT_SIZE.clamp(ui.mono_font_size) as f32;
    let density = match ui.density.effective() {
        sqyre_persist::UiDensity::Compact => sqyre_theme::Density::Compact,
        sqyre_persist::UiDensity::Normal => sqyre_theme::Density::Normal,
        sqyre_persist::UiDensity::Spacious => sqyre_theme::Density::Spacious,
    };
    Theme::new(palette, base, mono, density)
        .with_mono_ui(ui.ui_font_family.effective() == sqyre_persist::UiFontFamily::Monospace)
        .with_zoom(bounds::UI_SCALE.clamp(ui.ui_scale) as f32)
        .with_window(sqyre_theme::WindowLook {
            border: ui.window_border,
            decorations: decorations(ui),
        })
}

/// A zoom shortcut: a tenth more or less, or back to one.
pub(crate) fn zoom(ui: &mut UiSettings, press: ZoomPress) {
    let scale = &mut ui.ui_scale;
    let tenths = (*scale * 10.0).round();
    let to = match press {
        ZoomPress::In => tenths + 1.0,
        ZoomPress::Out => tenths - 1.0,
        ZoomPress::Reset => 10.0,
    };
    *scale = sqyre_persist::settings::bounds::UI_SCALE.clamp(to / 10.0);
}

/// Keep the settings problems in sync with the stored values:
/// one problem per unusable row, at its field's walk path,
/// removed when the value is fixed.
pub(crate) fn sync_problems(core: &mut Core) {
    let desired: Vec<(Path, String)> = core
        .settings
        .value
        .unusable_rows()
        .iter()
        .filter_map(|row| {
            let (group, key) = row.field.split_once('.')?;
            let section = match group {
                "runtime" => SettingsSection::General,
                "ui" => SettingsSection::Appearance,
                "overlay" => SettingsSection::Overlay,
                "sound" => SettingsSection::Sound,
                "data" => SettingsSection::Data,
                _ => return None,
            };
            let spec = section.specs().iter().find(|spec| spec.key == key);
            let advanced = spec.is_some_and(|spec| spec.advanced);
            let panel = if advanced { "advanced" } else { "basic" };
            // The walk path's field segment is the spec key; the
            // panic key has no spec, and its own name for a segment.
            let field_key = match spec {
                Some(spec) => spec.key,
                None if key == "panic_key" => "panic_key",
                None => return None,
            };
            Some((
                Path::named("page")
                    .child(Segment::Named(panel))
                    .child(Segment::Field(field_key)),
                row.message.clone(),
            ))
        })
        .collect();
    core.report.sync_settings(desired);
}
impl SqyreApp {
    /// Recompute the visible settings sections from the search query
    /// (section label/keywords, or any field's label/help in it).
    pub(crate) fn recompute_settings_sections(&mut self) {
        let query = self.settings_query.clone();
        self.settings_sections = SettingsSection::ALL
            .iter()
            .copied()
            .filter(|section| {
                query.trim().is_empty()
                    || name_matches(&query, section.label())
                    || section.keywords().iter().any(|k| name_matches(&query, k))
                    || (*section == SettingsSection::ActionDefaults
                        && sqyre_domain::action_type_table()
                            .iter()
                            .any(|meta| name_matches(&query, meta.label)))
                    || section.specs().iter().any(|spec| {
                        name_matches(&query, spec.label) || name_matches(&query, spec.help)
                    })
                    // "advanced" names every Advanced knob
                    // (lists.md): a section holding one stays,
                    // its advanced panel showing them unwrapped.
                    || (name_matches(&query, "advanced")
                        && section.specs().iter().any(|spec| spec.advanced))
            })
            .collect();
        if !self.settings_sections.contains(&self.selected_section) {
            if let Some(first) = self.settings_sections.first() {
                self.selected_section = *first;
            }
        }
    }
}
