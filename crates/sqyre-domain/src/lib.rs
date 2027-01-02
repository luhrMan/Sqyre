//! Domain model for macros and the [`ACTION_KIND_COUNT`] action kinds.
//!
//! Action `type` strings and field names are the YAML wire vocabulary
//! (`while`, `navigateselect`, `searcharea`, …). UIDs are runtime-only unless
//! injected for undo/clipboard snapshots.

#![forbid(unsafe_code)]

extern crate self as sqyre_domain;

mod action;
mod app_id;
mod atlas;
mod bindings;
mod bounded;
mod color;
mod coord_ref;
mod count;
mod empty;
mod entity_id;
mod entity_refs;
mod expr;
mod expr_error;
mod grid;
mod item_ref;
mod item_sort;
mod keys;
mod kind_ops;
mod known_vars;
mod list_sort;
mod log_type;
mod macro_model;
mod mask;
mod match_map;
mod match_method;
mod mouse_path;
mod names;
mod native_keys;
mod new_values;
mod ocr_match;
mod overlay_button;
mod plane_flip;
mod program;
mod program_entity;
mod run_options;
mod scalar;
mod set_value;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
mod text_serde;
mod units;
mod variables;
pub mod varref;
mod wire_default;
mod yaml_text;

pub use action::*;
pub use sqyre_fields_derive::Fields;

/// Support paths for `#[derive(Fields)]`'s generated code. Only the derive
/// names them.
#[doc(hidden)]
pub mod __private {
    pub use crate::action::fields::concat;
    pub use crate::{
        AsName, AsNumber, AsScalar, AsText, BindingRole, Bounded, Chosen, Differs, FieldId,
        FieldKind, FieldMut, FieldRef, FieldSpec, FieldType, Fields, FormSide, NewValues, Show,
        Unused, Visit,
    };
}
pub use action::meta::{
    action_type_table, ActionCategory, ActionTypeMeta, DelayClass, ACTION_KIND_COUNT,
};
pub use app_id::{APP_ID, BINARY_NAME};
pub use atlas::{assemble_atlas_nodes, AtlasLayout, AtlasMemberFault, AtlasNode, AtlasPos, NavDir};
pub use bindings::{BindingRole, VariableBinding};
pub use bounded::{Bounded, BoundedNum};
pub use color::{ColorSource, Rgb};
pub use coord_ref::{
    program_ref, AreaTarget, CoordEntity, CoordRef, EntityRef, Follow, PointTarget,
};
pub use count::{Count, CountError};
pub use empty::{EMPTY_NONE, EMPTY_NOT_SET, EMPTY_UNSET};
pub use entity_id::EntityId;
pub use entity_refs::{
    apply_tag_change, tag_change, EntityChange, EntityTarget, HotkeyTagFilters, RefEdit, RefHolder,
};
pub use expr::{evaluate_expression, numeric_to_scalar};
pub use expr_error::{ExprError, ResolveError};
pub use grid::{
    cell_containing, grid_cell_rect, grid_item_placements, CellSelection, GridPlacement,
};
pub use item_ref::{variant_name, ItemRef, ItemTarget};
pub use item_sort::{
    expand_image_search_targets, item_matches_tag_filters, ordered_catalog_items,
    ordered_item_targets, CatalogItemRef, CatalogItemSort, ItemSortInfo,
};
pub use keys::{
    failsafe_modifiers_held, is_failsafe_chord, join_keys, validate_continue_key,
    validate_not_failsafe, Key, KeyError, FAILSAFE_KEYS, FAILSAFE_LABEL,
};
pub use kind_ops::{Creatable, Deletable, Duplicable, Movable, OpKind, Referable, Renamable};
pub use known_vars::*;
pub use list_sort::{ListSort, OwnSort};
pub use log_type::{LogTag, LogType};
pub use macro_model::*;
pub use match_map::MatchMap;
pub use match_method::MatchMethod;
pub use mouse_path::{MousePath, PathStep, Track, TrackError};
pub use names::{
    case_folded, kind, shared_spelling, EntityName, Kind, NameKey, NameMut, TagFilter, TagKey,
    TagName,
};
pub use native_keys::{
    evdev_code, key_for_evdev_code, key_for_windows_vk, windows_is_extended, windows_vk,
};
pub use new_values::NewValues;
pub use ocr_match::OcrMatchMode;
pub use overlay_button::{OverlayButton, ShowWhenFound};
pub use plane_flip::PlaneFlip;
pub use program::{
    Atlas, AtlasMember, AtlasMemberError, AtlasTarget, Coordinates, Entities, GridSize, Item, Mask,
    MonitorSlot, Point, Program, ProgramMeta, Resolution, ResolutionError, SearchArea, StackSize,
};
pub use program_entity::{
    EntityKind, FileLayout, KindSpec, NameRule, ProgramEntityKind, ReservedName,
};
pub use run_options::RunOptions;
pub use scalar::*;
pub use set_value::{
    expand_variable_refs, looks_like_arithmetic, resolve_coordinate, resolve_scalar_int,
    resolve_set_variable_value, resolve_variables_in_text, text_has_var_ref,
};
pub use units::{Millis, Percent, Seconds};
pub use variables::*;
pub use wire_default::{is_default, SameAsWritten};
pub use yaml_text::{reads_as_itself, reads_as_literal};
