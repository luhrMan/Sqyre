//! Shared Settings UI helpers and search keywords.

pub(crate) use super::rows::{settings_section, SectionCx, SettingSection, SettingsRows};
use egui;
use std::path::PathBuf;

/// Appearance also matches action-color category labels ("Detection", …).
pub(crate) fn action_color_label_matches(q: crate::text::Query<'_>, label: &str) -> bool {
    !q.is_empty() && q.matches(label)
}

/// Numeric `num_entry` that writes back and reports whether to mark dirty.
pub(crate) fn dirty_num<Num: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    value: &mut Num,
    tip: &str,
    configure: impl FnOnce(crate::widgets::NumEntry<'_, Num>) -> crate::widgets::NumEntry<'_, Num>,
) -> bool {
    let mut v = *value;
    let changed = ui
        .add(configure(crate::widgets::num_entry(&mut v)).tip(tip))
        .changed();
    if changed {
        *value = v;
    }
    changed
}

/// [`dirty_num`] followed by a Reset that restores `default`; true when
/// either changed `value`.
pub(crate) fn dirty_num_reset<Num: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    value: &mut Num,
    default: Num,
    tip: &str,
    configure: impl FnOnce(crate::widgets::NumEntry<'_, Num>) -> crate::widgets::NumEntry<'_, Num>,
) -> bool {
    let mut changed = dirty_num(ui, value, tip, configure);
    if settings_reset_btn(ui, "Reset to default").clicked() {
        *value = default;
        changed = true;
    }
    changed
}

/// Labeled horizontal row: `label` + [`dirty_num`].
pub(crate) fn dirty_labeled_num<Num: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    value: &mut Num,
    label: impl Into<egui::WidgetText>,
    tip: &str,
    configure: impl FnOnce(crate::widgets::NumEntry<'_, Num>) -> crate::widgets::NumEntry<'_, Num>,
) -> bool {
    let mut dirty = false;
    ui.horizontal(|ui| {
        ui.label(label);
        dirty = dirty_num(ui, value, tip, configure);
    });
    dirty
}

/// Tip-named Reset chrome (Settings keeps checkbox prose; action verbs are icons).
pub(crate) fn settings_reset_btn(ui: &mut egui::Ui, tip: &str) -> egui::Response {
    ui.add(crate::widgets::Button::icon(
        egui_phosphor::regular::ARROW_COUNTER_CLOCKWISE,
        tip,
    ))
}

pub(crate) fn settings_choose_btn(ui: &mut egui::Ui, tip: &str) -> egui::Response {
    crate::widgets::pick_icon_button(ui, tip)
}

pub(crate) fn settings_folder_btn(ui: &mut egui::Ui, tip: &str) -> egui::Response {
    ui.add(crate::widgets::Button::icon(
        egui_phosphor::regular::FOLDER_OPEN,
        tip,
    ))
}

/// If the user picked `.sqyre` itself, use it; otherwise treat the pick as its parent.
pub(crate) fn resolve_sqyre_dir_from_pick(picked: PathBuf) -> PathBuf {
    if picked
        .file_name()
        .is_some_and(|n| n == sqyre_ports::APP_DIR_NAME)
    {
        picked
    } else {
        picked.join(sqyre_ports::APP_DIR_NAME)
    }
}
