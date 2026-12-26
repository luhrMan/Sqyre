//! The picker of a reference field, which takes the right panel (`shell.md`).

use sqyre_domain::{kind, Action, EntityId};
use sqyre_ui::{Path, Segment, ViewCx as _};

use crate::core::Core;
use crate::field_path::{ref_field_at, FieldEdit, FieldValue};
use crate::forms::ACTION_FORM;
use crate::view::macros::RefPickerView;

/// The picker of the reference field picked for, in the form of an action
/// or of an action default. Which action has its form open is told to it.
#[derive(Default)]
pub(super) struct RefPicker {
    open: Option<Open>,
}

/// The field: the action it belongs to, its field segments
/// below that action's form (`Field`/`Index` walk segments), and
/// its full walk path (the intents a pick or close arrives on).
struct Open {
    action: EntityId<kind::Action>,
    segments: Vec<Segment>,
    path: Path,
}

impl RefPicker {
    /// Open the picker of the field at `path`, when that is one of `form`'s.
    pub(super) fn open(&mut self, form: Option<&Action>, path: &Path) {
        let segments = path.segments().strip_prefix(ACTION_FORM);
        if let (Some(segments), Some(action)) = (segments, form) {
            self.open = Some(Open {
                action: action.id,
                segments: segments.to_vec(),
                path: path.clone(),
            });
        }
    }

    pub(super) fn close(&mut self) {
        self.open = None;
    }

    /// Close the picker of the field at `path`, if it is the one open.
    pub(super) fn close_at(&mut self, path: &Path) {
        self.open.take_if(|open| open.path == *path);
    }

    /// Whether `path` is in the open picker.
    pub(super) fn holds(&self, path: &Path) -> bool {
        let open = self.open.as_ref();
        open.is_some_and(|open| path.segments().starts_with(open.path.segments()))
    }

    /// What the pick at `path` writes into `form`: the index under the
    /// open field's path names the option.
    pub(super) fn picked(
        &self,
        core: &Core,
        form: Option<&Action>,
        path: &Path,
    ) -> Option<FieldEdit> {
        let open = self.open.as_ref()?;
        let Some(Segment::Index(index)) = path.segments().last() else {
            return None;
        };
        let (kind, _, _) = ref_field_at(&form?.kind, &open.segments)?;
        let option = core.cx.ref_options(kind).into_iter().nth(*index)?;
        Some(FieldEdit {
            segments: open.segments.clone(),
            value: FieldValue::Ref(option.wire),
        })
    }

    /// The open picker, while its field still resolves in `form`. It closes
    /// when the form is another action's.
    pub(super) fn view(&mut self, core: &Core, form: Option<&Action>) -> Option<RefPickerView> {
        let form = form?;
        self.open.take_if(|open| open.action != form.id);
        let open = self.open.as_ref()?;
        let (kind, label, current) = ref_field_at(&form.kind, &open.segments)?;
        Some(RefPickerView {
            label,
            current,
            options: core.cx.ref_options(kind),
            path: open.path.clone(),
        })
    }
}
