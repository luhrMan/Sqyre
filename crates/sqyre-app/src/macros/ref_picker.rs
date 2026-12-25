//! The picker of a reference field, which takes the right panel (`shell.md`).

use sqyre_domain::{kind, EntityId};
use sqyre_ui::{Path, Segment};

use crate::field_path::ref_field_at;
use crate::{view, SqyreApp};

/// The reference field whose picker is open in the right panel
/// (`shell.md`): the action it belongs to, its field segments
/// below that action's form (`Field`/`Index` walk segments), and
/// its full walk path (the intents a pick or close arrives on).
#[derive(Clone)]
pub(crate) struct RefPicker {
    pub(crate) action: EntityId<kind::Action>,
    pub(crate) segments: Vec<Segment>,
    pub(crate) path: Path,
}

impl SqyreApp {
    /// The picker view for the open reference field, when it
    /// still resolves in the action's form (`shell.md`).
    pub(crate) fn ref_picker_view(&mut self) -> Option<view::macros::RefPickerView> {
        use sqyre_ui::ViewCx as _;
        let picker = self.ref_picker.clone()?;
        let action = self.form_action()?;
        if action.id != picker.action {
            self.ref_picker = None;
            return None;
        }
        let (kind, label, current) = ref_field_at(&action.kind, &picker.segments)?;
        let options = self.core.cx.ref_options(kind);
        Some(view::macros::RefPickerView {
            label,
            current,
            options,
            path: picker.path,
        })
    }
}
