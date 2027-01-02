//! The Settings page: its sections and search, and the panic key being
//! chosen. Also what the settings decide elsewhere: the look, the panic
//! key, the diagnostic log and the problems of unusable values.

pub(crate) mod action_defaults;
mod permissions;
#[cfg(test)]
mod tests;

use sqyre_domain::{Action, OwnSort};
use sqyre_persist::{PanicKey, Settings, UiSettings};
use sqyre_theme::{Color, Palette, Parts, Theme};
use sqyre_ui::{FrameCx, PanelOpening, Path, Segment, SidePanel, ZoomPress};

use crate::core::{Core, Platform, SettingsStore};
use crate::forms::ACTION_FORM;
use crate::view::settings::{
    DataToolsView, PartsView, SettingsPageView, SettingsSection, UpdateView,
};
use action_defaults::ActionDefaults;
use permissions::Permissions;

/// The Settings page. The settings themselves are the core's: an edit is
/// live, so the page holds no draft of them.
pub(crate) struct SettingsPage {
    selected: SettingsSection,
    query: String,
    sort: OwnSort,
    /// What there is to find, for the search to suggest.
    names: Vec<String>,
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
            sort: OwnSort::default(),
            names: crate::catalog::suggestions(SettingsSection::names()),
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

    /// Unselect the action type; Action defaults stays.
    pub(crate) fn deselect_default(&mut self) {
        self.defaults.deselect();
    }

    fn show(&mut self, platform: &Platform, section: SettingsSection) {
        let entering = self.selected != section;
        self.selected = section;
        if entering && section == SettingsSection::ActionDefaults {
            self.defaults.select_first();
        }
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
            // The right panel stays as it is while the user types: the
            // middle says where an advanced match is
            // (`settings-preferences.md`).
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

    /// Drop the search when `path` is a section something outside the
    /// page asks for, so nothing in it stays hidden.
    pub(crate) fn unhide(&mut self, path: &Path) {
        if SettingsSection::ALL.iter().any(|s| s.path() == *path) {
            self.clear_query();
        }
    }

    /// Drop the settings search, so a section or field it hid can show.
    fn clear_query(&mut self) {
        self.query.clear();
        self.filter();
    }

    /// Show the section that holds the problem at `path`, and the right
    /// panel when that problem is an advanced setting.
    pub(crate) fn reveal_problem(&mut self, core: &mut crate::core::Core, path: &Path) {
        let Some(section) = section_holding(path) else {
            return;
        };
        let key = path.first_field();
        self.clear_query();
        self.show(&core.platform, section);
        self.defaults.select(path);
        let advanced = path.has_named("advanced")
            || key.is_some_and(|key| {
                section
                    .specs()
                    .iter()
                    .any(|spec| spec.key == key && spec.advanced)
            });
        if advanced || self.fills_right_panel() {
            open_panel(core, SidePanel::Right);
        }
    }

    /// Show the sections the query finds, by their label and keywords or
    /// by anything in them.
    fn filter(&mut self) {
        let query = &self.query;
        self.sections = SettingsSection::ALL
            .iter()
            .copied()
            .filter(|section| section.is_found(query))
            .collect();
        self.sort
            .sort(&mut self.sections, |section| section.label());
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
    /// shows of the backups and the updates, and the optional parts.
    pub(crate) fn view<'a>(
        &'a mut self,
        store: &'a mut SettingsStore,
        data_tools: DataToolsView,
        update: UpdateView,
        parts: PartsView,
    ) -> SettingsPageView<'a> {
        let selected = self.selected;
        let defaults = if selected == SettingsSection::ActionDefaults {
            self.defaults.rows(&store.value)
        } else {
            Vec::new()
        };
        SettingsPageView {
            names: &self.names,
            sections: &self.sections,
            selected,
            query: &mut self.query,
            sort: &mut self.sort,
            settings: &mut store.value,
            panic_capturing: &mut self.panic_capturing,
            panic_captured: &mut self.panic_captured,
            data_tools,
            update,
            parts,
            default_form: self.defaults.view(&defaults),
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
/// environment still decides. The terminal shows the types that are on.
pub(crate) fn sync_logging(settings: &Settings) {
    let on = settings.runtime.diagnostic_logging;
    sqyre_ports::diag::set_disk_logging(on.then_some(true));
    sqyre_ports::diag::show_on_stderr(|log_type| settings.logging.shows(log_type));
}

/// The colour a setting names, else `unset`.
fn colour(hex: &str, unset: Color) -> Color {
    sqyre_domain::Rgb::parse(hex).map_or(unset, |rgb| Color::rgb(rgb.r, rgb.g, rgb.b))
}

/// The app's colours: the accent, else the brand gold; each part that
/// follows it, else its own; and the action colours.
pub(crate) fn palette(ui: &UiSettings) -> Palette {
    let accent = colour(&ui.accent_color, sqyre_theme::BRAND_GOLD);
    let own = &ui.part_colors;
    let part = |hex: &str| colour(hex, accent);
    let parts = Parts {
        window_border: part(&own.window_border),
        headers: part(&own.headers),
        lines: part(&own.lines),
        selection: part(&own.selection),
        toolbar_shield: part(&own.toolbar_shield),
        window_icon: part(&own.window_icon),
        tray_icon: part(&own.tray_icon),
        hub_button: part(&own.hub_button),
        overlay_buttons: part(&own.overlay_buttons),
        desktop_marks: part(&own.desktop_marks),
    };
    let mut palette = Palette::with_parts(accent, parts);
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
        *fill = colour(hex, *fill);
    }
    palette
}

/// What the desktop is marked in.
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn mark_color(ui: &UiSettings) -> sqyre_domain::Rgb {
    let color = palette(ui).parts.desktop_marks;
    sqyre_domain::Rgb::new(color.r(), color.g(), color.b())
}

/// The app's look, built from the persisted appearance preferences:
/// font sizes clamped at this point of use, and its [`palette`].
pub(crate) fn theme(ui: &UiSettings) -> Theme {
    use sqyre_persist::settings::bounds;
    let palette = palette(ui);
    let base = bounds::UI_FONT_SIZE.clamp(ui.ui_font_size) as f32;
    let mono = bounds::MONO_FONT_SIZE.clamp(ui.mono_font_size) as f32;
    let density = match ui.density.effective() {
        sqyre_persist::UiDensity::Compact => sqyre_theme::Density::Compact,
        sqyre_persist::UiDensity::Normal => sqyre_theme::Density::Normal,
        sqyre_persist::UiDensity::Spacious => sqyre_theme::Density::Spacious,
    };
    Theme::new(palette, base, mono, density)
        .with_mono_ui(ui.ui_font_family.effective() == sqyre_persist::UiFontFamily::Monospace)
        .with_line_wrap(ui.line_wrap)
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

/// The saved open flag of the panel at `side`.
pub(crate) fn panel_open(ui: &mut UiSettings, side: SidePanel) -> &mut bool {
    match side {
        SidePanel::Left => &mut ui.left_panel_open,
        SidePanel::Right => &mut ui.right_panel_open,
    }
}

/// Open or close a side panel.
pub(crate) fn toggle_panel(core: &mut Core, side: SidePanel) {
    let open = panel_open(&mut core.settings.value.ui, side);
    *open = !*open;
    show_panels(&mut core.cx, &core.settings.value.ui);
}

/// Open a side panel, if it is closed.
pub(crate) fn open_panel(core: &mut Core, side: SidePanel) {
    if !*panel_open(&mut core.settings.value.ui, side) {
        toggle_panel(core, side);
    }
}

/// The path of the setting or control `key` in the middle of the page.
pub(crate) fn basic_path(key: &'static str) -> Path {
    panel_path(false).child(Segment::Field(key))
}

/// The path of the settings in the middle, or of the `advanced` ones on the
/// right.
fn panel_path(advanced: bool) -> Path {
    let panel = if advanced { "advanced" } else { "basic" };
    Path::named("page").child(Segment::Named(panel))
}

/// The settings section that holds the problem at `path`.
pub(crate) fn section_holding(path: &Path) -> Option<SettingsSection> {
    if path.segments().starts_with(ACTION_FORM) {
        return Some(SettingsSection::ActionDefaults);
    }
    let named = path
        .segments()
        .iter()
        .rev()
        .find_map(|segment| match segment {
            Segment::Named(name) => SettingsSection::from_path_name(name),
            _ => None,
        });
    named.or_else(|| {
        let key = path.first_field()?;
        match key {
            "reload" => Some(SettingsSection::Data),
            "panic-save" | "panic-off" | "panic_key" => Some(SettingsSection::General),
            key => SettingsSection::ALL
                .iter()
                .copied()
                .find(|section| section.specs().iter().any(|spec| spec.key == key)),
        }
    })
}

/// Tell the walk which side panels the settings have open, and what
/// opens a closed one.
pub(crate) fn show_panels(cx: &mut FrameCx, ui: &UiSettings) {
    let opening = if ui.open_panels_on_hover {
        PanelOpening::Hover
    } else {
        PanelOpening::Click
    };
    cx.set_panels(ui.left_panel_open, ui.right_panel_open, opening);
}

/// Give the forms what new actions and overlay buttons start with, but
/// only when the settings that say so changed.
pub(crate) fn offer_new_values(core: &mut Core) {
    let store = &mut core.settings;
    let defaults = &store.value.runtime.action_defaults;
    let overlay = &store.value.overlay;
    if matches!(&store.offered, Some((d, o)) if d == defaults && o == overlay) {
        return;
    }
    store.offered = Some((defaults.clone(), overlay.clone()));
    core.cx
        .set_new_values(action_defaults::new_values(&store.value));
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
            let key = row.keys.first()?;
            let section = match row.group {
                "runtime" => SettingsSection::General,
                "ui" => SettingsSection::Appearance,
                "overlay" => SettingsSection::Overlay,
                "sound" => SettingsSection::Sound,
                "data" => SettingsSection::Data,
                "logging" => SettingsSection::Logging,
                _ => return None,
            };
            let spec = section.specs().iter().find(|spec| spec.key == *key);
            let advanced = spec.is_some_and(|spec| spec.advanced);
            // The walk's path: a segment per key. The panic key, which has
            // no spec, is at its own.
            let path = panel_path(advanced).join(row.keys.iter().map(|key| Segment::Field(key)));
            Some((path, row.message.clone()))
        })
        .collect();
    core.report.sync_settings(desired);
}
