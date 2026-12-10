//! Action kinds and tree helpers.

mod model;
mod tree;
mod wire_schema;

pub use model::*;
pub use tree::{InsertSlot, TreeError, TreeNodeRef};
pub use wire_schema::{
    action_wire_desc, enum_values_for_field, macro_wire_fields, ActionWireDesc, WireField,
    WireFieldKind, ACTION_COMMON_FIELDS, ACTION_WIRE_DESCS,
};
