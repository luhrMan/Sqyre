//! The Settings page: its sections and search, and the panic key being
//! chosen. Also what the settings decide elsewhere: the look, the panic
//! key, the diagnostic log and the problems of unusable values.

pub(crate) mod action_defaults;
mod permissions;
#[cfg(test)]
mod tests;

use sqyre_domain::Action;
use sqyre_persist::{PanicKey, Settings, UiSettings};
use sqyre_theme::{Palette, Theme};
use sqyre_ui::{name_matches, Path, Segment, SidePanel, ZoomPress};

use crate::core::{Core, Platform, SettingsStore};
use crate::forms::ACTION_FORM;
use crate::view::macros::RefPickerView;
use crate::view::settings::{DataToolsView, SettingsPageView, SettingsSection, UpdateView};
use action_defaults::ActionDefaults;
use permissions::Permissions;

/// The Settings page. The settings themselves are the core's: an edit is
/// live, so the page holds no draft of them.
pub(crate) struct SettingsPage {
    selected: SettingsSection,
    query: String,
    /// The sections the query finds.
    sections: Vec<SettingsSection>,
    /// The panic key's row waits for a key.
    panic_capturing: bool,
    /// The key chosen in it, until it is saved.
    panic_captured: Option<String>,
    defaults: ActionDefaults,
    permissions: Permissions,
}

impl Default for SettingsPage {
    fn default() -> Self {
        Self {
            selected: SettingsSection::General,
            query: String::new(),
            sections: SettingsSection::ALL.to_vec(),
            panic_capturing: false,
            panic_captured: None,
            defaults: ActionDefaults::default(),
            permissions: Permissions::default(),
        }
    }
}

impl SettingsPage {
    /// Whether `path` is a section's or a default's row, which is then
    /// selected.
    pub(crate) fn select(&mut self, platform: &Platform, path: &Path) -> bool {
        if self.defaults.select(path) {
            return true;
        }
        let Some(Segment::Named(name)) = path.segments().last() else {
            return false;
        };
        let section = SettingsSection::from_path_name(name);
        if let Some(section) = section {
            self.show(platform, section);
        }
        section.is_some()
    }

    /// Whether the right panel has something to show for the section on
    /// show: a type's default, or advanced settings.
    pub(crate) fn fills_right_panel(&self) -> bool {
        self.selected == SettingsSection::ActionDefaults || self.selected.has_advanced()
    }

    fn show(&mut self, platform: &Platform, section: SettingsSection) {
        self.selected = section;
        if section == SettingsSection::Permissions {
            // The first visit probes on its own, as
            // the old panel did on paint.
            self.permissions.probe(platform);
        }
    }

    /// Follow a probe of the permissions.
    pub(crate) fn poll(&mut self, platform: &Platform) {
        self.permissions.poll(platform);
    }

    /// Whether `path` is one of the page's own controls, which is then
    /// carried out. A setting's field needs nothing here: its edit is
    /// live, and saved when it settles.
    pub(crate) fn edited(&mut self, core: &mut Core, path: &Path) {
        if path.segments().starts_with(ACTION_FORM) {
            self.defaults.edited(core, path);
        } else if path.has_field("search") {
            self.filter();
        } else if path.has_field("panic-save") {
            if let Some(wire) = self.panic_captured.take() {
                if let Some(key) = sqyre_domain::Key::try_parse(&wire) {
                    core.settings.value.runtime.panic_key = Some(PanicKey::Key(key));
                }
            }
            self.panic_capturing = false;
        } else if path.has_field("panic-off") {
            core.settings.value.runtime.panic_key = None;
        } else {
            self.permissions.edited(&core.platform, path);
        }
    }

    /// Show the sections the query finds: by their label and keywords, or
    /// by the label and help of any field in them.
    fn filter(&mut self) {
        let query = &self.query;
        self.sections = SettingsSection::ALL
            .iter()
            .copied()
            .filter(|section| {
                query.trim().is_empty()
                    || name_matches(query, section.label())
                    || section.keywords().iter().any(|k| name_matches(query, k))
                    || (*section == SettingsSection::ActionDefaults
                        && sqyre_domain::action_type_table()
                            .iter()
                            .any(|meta| name_matches(query, meta.label)))
                    || section.specs().iter().any(|spec| {
                        name_matches(query, spec.label) || name_matches(query, spec.help)
                    })
                    // "advanced" names every Advanced knob
                    // (lists.md): a section holding one stays,
                    // its advanced panel showing them unwrapped.
                    || (name_matches(query, "advanced")
                        && section.has_advanced())
            })
            .collect();
        if !self.sections.contains(&self.selected) {
            if let Some(first) = self.sections.first() {
                self.selected = *first;
            }
        }
    }

    /// Edit the selected type's default while its section is on show:
    /// `shown` is whether this page is.
    pub(crate) fn sync_form(&mut self, core: &Core, shown: bool) {
        let shown = shown && self.selected == SettingsSection::ActionDefaults;
        self.defaults.sync_form(core, shown);
    }

    /// The default being edited, as its form has it: what the field
    /// pickers and recorders of the other pages' forms work on then.
    pub(crate) fn open_default(&self) -> Option<&Action> {
        self.defaults.open()
    }

    /// Edit the open default; `change` says whether it did.
    pub(crate) fn edit_default(
        &mut self,
        core: &mut Core,
        change: impl FnOnce(&mut Action) -> bool,
    ) {
        self.defaults.edit(core, change);
    }

    /// The page over the settings in `store`, with what the Data section
    /// shows of the backups and the updates. `ref_picker` stands in for
    /// the open default's form.
    pub(crate) fn view<'a>(
        &'a mut self,
        store: &'a mut SettingsStore,
        data_tools: DataToolsView,
        update: UpdateView,
        ref_picker: Option<RefPickerView>,
    ) -> SettingsPageView<'a> {
        let selected = self.selected;
        let defaults = if selected == SettingsSection::ActionDefaults {
            self.defaults.rows(&store.value)
        } else {
            Vec::new()
        };
        SettingsPageView {
            sections: &self.sections,
            selected,
            query: &mut self.query,
            settings: &mut store.value,
            panic_capturing: &mut self.panic_capturing,
            panic_captured: &mut self.panic_captured,
            data_tools,
            update,
            default_form: self.defaults.view(&defaults, ref_picker),
            defaults,
            permissions_missing: self.permissions.any_needed(),
            permissions: (selected == SettingsSection::Permissions)
                .then(|| self.permissions.view()),
        }
    }
}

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

/// Open or close a side panel.
pub(crate) fn toggle_panel(core: &mut Core, side: SidePanel) {
    let ui = &mut core.settings.value.ui;
    let open = match side {
        SidePanel::Left => &mut ui.left_panel_open,
        SidePanel::Right => &mut ui.right_panel_open,
    };
    *open = !*open;
    show_panels(core);
}

/// Open the right panel, if it is closed.
pub(crate) fn open_right_panel(core: &mut Core) {
    if !core.settings.value.ui.right_panel_open {
        toggle_panel(core, SidePanel::Right);
    }
}

/// Show the side panels the settings have open.
pub(crate) fn show_panels(core: &mut Core) {
    let ui = &core.settings.value.ui;
    core.cx.set_panels(ui.left_panel_open, ui.right_panel_open);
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
            let (key, inner) = row.keys.split_first()?;
            let section = match row.group {
                "runtime" => SettingsSection::General,
                "ui" => SettingsSection::Appearance,
                "overlay" => SettingsSection::Overlay,
                "sound" => SettingsSection::Sound,
                "data" => SettingsSection::Data,
                _ => return None,
            };
            let spec = section.specs().iter().find(|spec| spec.key == *key);
            let advanced = spec.is_some_and(|spec| spec.advanced);
            let panel = if advanced { "advanced" } else { "basic" };
            // The walk's path: a segment per key. The panic key, which has
            // no spec, is at its own.
            let panel = Path::named("page").child(Segment::Named(panel));
            let path = inner
                .iter()
                .fold(panel.child(Segment::Field(key)), |path, key| {
                    path.child(Segment::Field(key))
                });
            Some((path, row.message.clone()))
        })
        .collect();
    core.report.sync_settings(desired);
}
