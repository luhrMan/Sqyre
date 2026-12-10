//! The prompt for renaming an entity onto a name its kind already uses:
//! Overwrite, Clear or Cancel (Enter = Overwrite), listing every reference
//! Clear clears and marking the ones Overwrite clears too.

use super::Answers;
use crate::widgets::ConfirmKind;
use sqyre_domain::{EntityTarget, RefHolder};
use sqyre_persist::{EntityOp, Library, Replace};

/// What the replace prompt offers beside Cancel, in [`replace_of`] order.
pub(crate) const REPLACE_ANSWERS: Answers = Answers::Choices(
    &[
        ("Overwrite", ConfirmKind::Destructive),
        ("Clear", ConfirmKind::Destructive),
    ],
    Some(0),
);

/// The [`Replace`] the prompt's answer `choice` stands for.
pub(crate) fn replace_of(choice: usize) -> Replace {
    if choice == 0 {
        Replace::Overwrite
    } else {
        Replace::Clear
    }
}

/// A rename onto a taken name waiting for its answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplaceConfirm {
    pub target: EntityTarget,
    pub new_name: String,
    /// Every reference Clear clears; the ones Overwrite clears too end in
    /// [`OVERWRITE_CLEARS`].
    lines: Vec<String>,
}

/// The mark on a reference Overwrite clears too.
pub(crate) const OVERWRITE_CLEARS: &str = " (Overwrite clears it too)";

impl ReplaceConfirm {
    /// The prompt for renaming `target` onto `new_name`, from the library's
    /// previews of both answers; `extra` are the caller's own holders.
    pub fn new(
        library: &Library,
        target: EntityTarget,
        new_name: String,
        extra: &[&dyn RefHolder],
    ) -> Self {
        let cleared = |replace| -> Vec<String> {
            let op = EntityOp::Rename {
                target: target.clone(),
                new_name: new_name.clone(),
                replace: Some(replace),
            };
            library
                .preview(&[op], extra)
                .map(|r| r.cleared.iter().map(ToString::to_string).collect())
                // The rename itself reports why it can't run.
                .unwrap_or_default()
        };
        let by_overwrite = cleared(Replace::Overwrite);
        let lines = cleared(Replace::Clear)
            .into_iter()
            .map(|line| {
                if by_overwrite.contains(&line) {
                    format!("{line}{OVERWRITE_CLEARS}")
                } else {
                    line
                }
            })
            .collect();
        Self {
            target,
            new_name,
            lines,
        }
    }

    /// Every reference Clear clears, one line each.
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    /// The question, then the references.
    pub(crate) fn paint(&self, ui: &mut egui::Ui) {
        let kind = self.target.kind().spec();
        ui.label(format!(
            "{} “{}” already exists. Overwrite replaces it and keeps the references that \
             still fit; Clear replaces it and clears every reference to it.",
            kind.title, self.new_name
        ));
        super::paint_ref_lines(ui, &self.lines);
    }
}
