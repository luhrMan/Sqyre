//! Action kinds and tree helpers.

mod model;
mod tree;
mod wire_schema;

pub use model::*;
pub use tree::{InsertSlot, TreeError, TreeNodeRef};
pub use wire_schema::{
    action_wire_desc, assert_enum_tables_match_domain, enum_values_for_field, macro_wire_fields,
    variable_type_values, ActionWireDesc, WireField, WireFieldKind, ACTION_COMMON_FIELDS,
    ACTION_WIRE_DESCS,
};
