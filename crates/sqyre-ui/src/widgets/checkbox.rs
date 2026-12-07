//! The shared checkbox primitive: one place for the help tooltip and the
//! checkbox chrome every labeled on/off setting uses.

/// A labeled checkbox — use through [`egui::Ui::add`] /
/// [`egui::Ui::add_enabled`]. The response's `changed()` is true when the user
/// flipped `checked`.
#[must_use = "add the checkbox to a Ui"]
pub(crate) struct Checkbox<'a> {
    checked: &'a mut bool,
    label: egui::WidgetText,
    tip: &'a str,
}

impl<'a> Checkbox<'a> {
    pub(crate) fn new(checked: &'a mut bool, label: impl Into<egui::WidgetText>) -> Self {
        Self {
            checked,
            label: label.into(),
            tip: "",
        }
    }

    /// Hover help; empty shows no tooltip. With an empty label it is also the
    /// AccessKit name, so screen readers never announce a nameless checkbox.
    pub(crate) fn tip(mut self, tip: &'a str) -> Self {
        self.tip = tip;
        self
    }
}

impl egui::Widget for Checkbox<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let unlabeled = self.label.is_empty();
        #[expect(
            clippy::disallowed_methods,
            reason = "the one place the raw egui checkbox is built"
        )]
        let response = ui.add(egui::Checkbox::new(self.checked, self.label));
        if unlabeled && !self.tip.is_empty() {
            let (enabled, checked, name) = (response.enabled(), *self.checked, self.tip);
            response.widget_info(|| {
                egui::WidgetInfo::selected(egui::WidgetType::Checkbox, enabled, checked, name)
            });
        }
        crate::help::tip(response, self.tip)
    }
}

#[cfg(test)]
mod tests {
    use egui::accesskit::Role;
    use egui_kittest::{
        kittest::{NodeT, Queryable},
        Harness,
    };

    use super::Checkbox;

    #[test]
    fn click_flips_value_and_reports_changed() {
        let mut harness = Harness::new_ui_state(
            |ui, state: &mut (bool, bool)| {
                let (checked, changed) = state;
                *changed |= ui
                    .add(Checkbox::new(checked, "Smooth").tip("Ease the move"))
                    .changed();
            },
            (false, false),
        );
        harness.get_by_role(Role::CheckBox).click();
        harness.run();
        assert_eq!(*harness.state(), (true, true));
    }

    /// An icon-row checkbox with no visible label is named by its tip.
    #[test]
    fn unlabeled_checkbox_is_named_by_its_tip() {
        let harness = Harness::new_ui_state(
            |ui, checked: &mut bool| {
                ui.add(Checkbox::new(checked, "").tip("Save into catalog"));
            },
            false,
        );
        let node = harness.get_by_label("Save into catalog");
        assert_eq!(node.accesskit_node().role(), Role::CheckBox);
    }
}
