//! Action kinds and tree helpers.

pub(crate) mod fields;
pub(crate) mod meta;
mod model;
mod press;
mod tree;

pub use fields::{
    AsName, AsNumber, AsScalar, AsText, Choice, Chosen, Differs, FieldId, FieldKind, FieldMut,
    FieldRef, FieldSpec, FieldType, Fields, FormSide, KeyedRows, MapKey, NumberMut, NumberRef,
    RowList, Show, Toggled, Unused, Visit, WireEnum, ELSE_ACTIONS, SUBACTIONS,
};
pub use model::*;
pub use press::{Press, PressError, PressInput};
pub use tree::{placement_allows, InsertSlot, TreeError, TreeNodeRef};
