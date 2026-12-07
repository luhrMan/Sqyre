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

    /// Hover help; empty shows no tooltip.
    pub(crate) fn tip(mut self, tip: &'a str) -> Self {
        self.tip = tip;
        self
    }
}

impl egui::Widget for Checkbox<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        #[expect(
            clippy::disallowed_methods,
            reason = "the one place the raw egui checkbox is built"
        )]
        let response = ui.add(egui::Checkbox::new(self.checked, self.label));
        crate::help::tip(response, self.tip)
    }
}

#[cfg(test)]
mod tests {
    use egui::accesskit::Role;
    use egui_kittest::{kittest::Queryable, Harness};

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
}
