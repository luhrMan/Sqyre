//! One field table per action type: what fields an action has, their wire
//! key, label, kind and where they show.
//!
//! Every consumer that needs an action's fields (the YAML check, YAML
//! completions, and later bindings, references, validate, pills and the
//! editor) reads [`ActionType::fields`] instead of matching on kinds, and
//! reaches the values through [`ActionKind::visit`] / [`ActionKind::visit_mut`].
//!
//! Each struct's list is written once, in a `field_list!` or `action_fields!`
//! block. That block generates the static spec list and the visits, which
//! destructure the struct without `..`: a field missing from its list does
//! not compile.

use std::fmt::Debug;

use super::model::{
    Action, ActionKind, Condition, ConditionClause, ConditionOperator, CoordinateOutputs,
    DetectionBranch, FindPixelData, HorizontalOrder, ImageSearchData, ItemSortBy, ItemSortThen,
    ListColumn, LoopJumpMode, MatchGrouping, MatchMethod, MatchMode, MatchOrder, MouseButton,
    NavChords, NavInputs, NavOptions, NavOutputs, NavigateSelectData, OcrData, PressState,
    PromptQuestion, PromptQuestionKind, RepeatMode, ScrollDirection, VariableAssignment,
    VerticalOrder, WaitMode, WaitTilFoundConfig,
};
use super::press::{Press, PressInput};
use crate::variables::VariableType;
use crate::{
    kind, ActionType, BindingRole, Bounded, ColorSource, CoordEntity, CoordRef, Count, EntityKind,
    EntityName, Key, Kind, NameMut, OcrMatchMode, PlaneFlip, ProgramEntityKind, ScalarValue,
    TagFilter, TagName, VarName,
};

/// One field of an action (or of a nested row, or of the macro document).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FieldSpec {
    /// Wire key; serde writes the same one.
    pub key: &'static str,
    /// The one label the editor, pills and validate use.
    pub label: &'static str,
    /// What the field is for, shown as its help (the field's doc comment).
    pub help: &'static str,
    pub kind: FieldKind,
    /// The YAML check reports the field when it is missing.
    pub required: bool,
    /// Validate reports the field when it is empty. A reference (`Ref`,
    /// `Coord`, `Refs`) may be saved empty and only blocks running; any other
    /// field also blocks saving.
    pub needed: bool,
    pub show: Show,
    /// Shown in the Advanced block rather than with the other fields.
    pub advanced: bool,
    /// Unit a number's value is shown with outside the editor (`ms`, `%`).
    pub unit: Option<&'static str>,
}

/// What a field holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FieldKind {
    Text,
    Bool,
    /// One of the listed wire strings.
    Enum(&'static [&'static str]),
    /// Number, text, true/false or nothing; text that looks like arithmetic
    /// must evaluate.
    Value,
    /// Number, or text that evaluates to one (an expression or variable).
    NumberExpr,
    Number,
    /// Number limited to the range.
    Bounded(Bounded),
    /// Name of one entity of this kind.
    Ref(EntityKind),
    /// A colour, or one variable holding one.
    Color,
    /// A loop count: a whole number from 0, or a number expression; empty
    /// for no count limit.
    Count,
    /// `program~name` (with an optional `@cells` suffix) of one program
    /// entity, written as null when unset.
    Coord(ProgramEntityKind),
    /// Names of entities of this kind.
    Refs(EntityKind),
    /// Name of a variable the action sets.
    Output(BindingRole),
    Key,
    Keys,
    /// Tags ([`TagName`]s).
    Tags,
    /// Image Search tag filters ([`TagFilter`]s).
    TagFilters,
    /// Rows, each with these fields.
    Rows(&'static [FieldSpec]),
    /// A mapping with these fields.
    Nested(&'static [FieldSpec]),
    /// Written under exactly one of these keys, with that key's value; the
    /// field's own key is not written.
    OneOf(&'static [FieldSpec]),
    /// These fields, on or off together: written beside the others when
    /// on, absent when off; the field's own key is not written.
    Toggle(&'static [FieldSpec]),
    /// A single action (the macro's `root`).
    Action,
    /// Nested actions (`subactions` / `elseactions`).
    Actions,
}

/// Where a field's value shows outside the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Show {
    /// Tree pill and tip.
    Tree,
    /// Tip only.
    Tip,
    Never,
}

impl FieldSpec {
    /// An optional field that shows nowhere.
    pub const fn new(key: &'static str, label: &'static str, kind: FieldKind) -> Self {
        Self {
            key,
            label,
            help: "",
            kind,
            required: false,
            needed: false,
            show: Show::Never,
            advanced: false,
            unit: None,
        }
    }

    pub const fn unit(self, unit: &'static str) -> Self {
        Self {
            unit: Some(unit),
            ..self
        }
    }

    pub const fn required(self) -> Self {
        Self {
            required: true,
            ..self
        }
    }

    pub const fn needed(self) -> Self {
        Self {
            needed: true,
            ..self
        }
    }

    pub const fn tree(self) -> Self {
        Self {
            show: Show::Tree,
            ..self
        }
    }

    pub const fn tip(self) -> Self {
        Self {
            show: Show::Tip,
            ..self
        }
    }

    /// The keys this field is written under: its own, or for a
    /// [`FieldKind::OneOf`] each of its alternatives'.
    pub fn wire_keys(&self) -> Vec<&'static str> {
        match self.kind {
            FieldKind::OneOf(fields) | FieldKind::Toggle(fields) => {
                fields.iter().flat_map(FieldSpec::wire_keys).collect()
            }
            _ => vec![self.key],
        }
    }

    /// Rows nested under this field, if it holds rows.
    pub const fn rows(&self) -> &'static [FieldSpec] {
        match self.kind {
            FieldKind::Rows(rows) => rows,
            _ => &[],
        }
    }

    /// The range of a [`FieldKind::Bounded`] field; any other kind fails
    /// const evaluation (see [`field_spec!`](crate::field_spec)).
    pub const fn bounded(&self) -> Bounded {
        match self.kind {
            FieldKind::Bounded(range) => range,
            _ => panic!("not a bounded field"),
        }
    }
}

impl ActionType {
    /// The field with wire key `key`; an unknown key fails const evaluation
    /// (see [`field_spec!`](crate::field_spec)).
    pub const fn field(self, key: &str) -> &'static FieldSpec {
        find_field(self.fields(), key)
    }
}

/// The field with wire key `key` in `fields`; an unknown key fails const
/// evaluation.
pub const fn find_field(fields: &'static [FieldSpec], key: &str) -> &'static FieldSpec {
    let mut i = 0;
    while i < fields.len() {
        if str_eq(fields[i].key, key) {
            return &fields[i];
        }
        i += 1;
    }
    panic!("no field with this key")
}

const fn str_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

/// A field's spec, looked up at compile time so an unknown key does not
/// build: `field_spec!(Move, "smoothlow")` (an action type's field),
/// `field_spec!(in PromptQuestion, "variablename")` (a row's or a nested
/// struct's field).
/// `field_spec!(bounded …)` also requires a ranged field.
#[macro_export]
macro_rules! field_spec {
    (bounded $($rest:tt)+) => {{
        const SPEC: &'static $crate::FieldSpec = $crate::field_spec!($($rest)+);
        const _: $crate::Bounded = SPEC.bounded();
        SPEC
    }};
    (in $Struct:ty, $key:literal) => {{
        const SPEC: &'static $crate::FieldSpec =
            $crate::find_field(<$Struct as $crate::Fields>::FIELDS, $key);
        SPEC
    }};
    ($Type:ident, $key:literal) => {{
        const SPEC: &'static $crate::FieldSpec = $crate::ActionType::$Type.field($key);
        SPEC
    }};
}

/// A struct whose fields have a spec list.
pub trait Fields {
    /// The struct's fields, in wire order.
    const FIELDS: &'static [FieldSpec];
}

/// Pairs each field's spec with its value, in wire order.
pub trait Visit: Debug {
    fn visit<'a>(&'a self, visitor: &mut dyn FnMut(&'static FieldSpec, FieldRef<'a>));
    fn visit_mut<'a>(&'a mut self, visitor: &mut dyn FnMut(&'static FieldSpec, FieldMut<'a>));
    /// The field with wire key `key` is one this value's other fields make
    /// unused: the executor never reads it, and validate skips it.
    fn ignores(&self, key: &str) -> bool;
}

/// The rows of a [`FieldKind::Rows`] field.
pub trait RowList: Debug {
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    fn row(&self, i: usize) -> &dyn Visit;
    fn row_mut(&mut self, i: usize) -> &mut dyn Visit;
}

impl<T: Visit> RowList for Vec<T> {
    fn len(&self) -> usize {
        <[T]>::len(self)
    }
    fn row(&self, i: usize) -> &dyn Visit {
        &self[i]
    }
    fn row_mut(&mut self, i: usize) -> &mut dyn Visit {
        &mut self[i]
    }
}

/// A field's type: the kind a `#[derive(Fields)]` field of it has unless it
/// says otherwise, and the unit its value shows with. A type that holds
/// several kinds (a coordinate, a list of references, a variable name) has
/// a `KIND` that fails to build, naming the attribute the field must give.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a field type",
    label = "this field's type has no `FieldType`",
    note = "implement `FieldType` for it, or mark the field `#[field(skip)]` if it is not saved"
)]
pub trait FieldType {
    /// The field's kind.
    const KIND: FieldKind;
    /// The unit the value shows with outside the editor (`ms`, `%`).
    const UNIT: Option<&'static str> = None;
}

macro_rules! field_types {
    ($($T:ty => $kind:expr;)+) => {
        $(impl FieldType for $T {
            const KIND: FieldKind = $kind;
        })+
    };
}

field_types! {
    String => FieldKind::Text;
    bool => FieldKind::Bool;
    i32 => FieldKind::Number;
    f64 => FieldKind::Number;
    ScalarValue => FieldKind::Value;
    Key => FieldKind::Key;
    Option<Key> => FieldKind::Key;
    Vec<Key> => FieldKind::Keys;
    Vec<Action> => FieldKind::Actions;
    Vec<TagName> => FieldKind::Tags;
    Vec<TagFilter> => FieldKind::TagFilters;
    ColorSource => FieldKind::Color;
    Option<Count> => FieldKind::Count;
    PressInput => FieldKind::OneOf(&PRESS_INPUTS);
    Press => FieldKind::Nested(<Press as Fields>::FIELDS);
    Option<Condition> => FieldKind::Toggle(<Condition as Fields>::FIELDS);
    Vec<String> => panic!("a list of names says what it names: `#[field(kind = Refs(..))]`");
    VarName => panic!("a variable name says what it does: `#[field(output = ..)]` when the action sets it, `#[field(kind = Text)]` when it reads it");
}

impl<K: CoordEntity> FieldType for CoordRef<K> {
    const KIND: FieldKind = FieldKind::Coord(K::ENTITY);
}

impl<K: Kind> FieldType for EntityName<K> {
    const KIND: FieldKind = FieldKind::Ref(K::KIND);
}

#[diagnostic::do_not_recommend]
impl<T: Fields + Visit> FieldType for Vec<T> {
    const KIND: FieldKind = FieldKind::Rows(T::FIELDS);
}

/// A string enum field's value, read and set by its wire string.
pub trait WireEnum: Debug {
    fn wire(&self) -> &'static str;
    /// The name the UI shows.
    fn label(&self) -> &'static str;
    /// Sets the value named `wire`; `false` (and no change) when no value has it.
    fn set_wire(&mut self, wire: &str) -> bool;
}

/// One field's value, borrowed.
#[derive(Debug, Clone, Copy)]
pub enum FieldRef<'a> {
    Text(&'a str),
    Bool(bool),
    Int(i32),
    Float(f64),
    Scalar(&'a ScalarValue),
    Point(&'a CoordRef<kind::Point>),
    Area(&'a CoordRef<kind::SearchArea>),
    Color(&'a ColorSource),
    Count(Option<&'a Count>),
    Strings(&'a [String]),
    Tags(&'a [TagName]),
    TagFilters(&'a [TagFilter]),
    Enum(&'a dyn WireEnum),
    Key(Option<Key>),
    Keys(&'a [Key]),
    Input(PressInput),
    Rows(&'a dyn RowList),
    Nested(&'a dyn Visit),
    /// A [`FieldKind::Toggle`]'s fields when on.
    Toggle(Option<&'a dyn Visit>),
    Actions(&'a [Action]),
}

/// One field's value, mutably borrowed.
#[derive(Debug)]
pub enum FieldMut<'a> {
    Text(&'a mut String),
    /// An entity or variable name; edits keep its key in step. What it
    /// names is the spec's [`FieldKind`] (`Ref` or `Output`).
    Name(NameMut<'a>),
    Bool(&'a mut bool),
    Int(&'a mut i32),
    Float(&'a mut f64),
    Scalar(&'a mut ScalarValue),
    Point(&'a mut CoordRef<kind::Point>),
    Area(&'a mut CoordRef<kind::SearchArea>),
    Color(&'a mut ColorSource),
    Count(&'a mut Option<Count>),
    Strings(&'a mut Vec<String>),
    Tags(&'a mut Vec<TagName>),
    TagFilters(&'a mut Vec<TagFilter>),
    Enum(&'a mut dyn WireEnum),
    Key(&'a mut Key),
    OptionalKey(&'a mut Option<Key>),
    Keys(&'a mut Vec<Key>),
    Input(&'a mut PressInput),
    Rows(&'a mut dyn RowList),
    Nested(&'a mut dyn Visit),
    Toggle(&'a mut dyn Toggled),
    Actions(&'a mut Vec<Action>),
}

/// A field value type: how [`Visit`] hands it out.
pub trait FieldValue {
    fn field_ref(&self) -> FieldRef<'_>;
    fn field_mut(&mut self) -> FieldMut<'_>;
}

macro_rules! field_value {
    ($($T:ty => $Ref:ident($r:pat => $read:expr), $Mut:ident;)+) => {
        $(impl FieldValue for $T {
            fn field_ref(&self) -> FieldRef<'_> {
                let $r = self;
                FieldRef::$Ref($read)
            }
            fn field_mut(&mut self) -> FieldMut<'_> {
                FieldMut::$Mut(self)
            }
        })+
    };
}

field_value! {
    String => Text(v => v), Text;
    bool => Bool(v => *v), Bool;
    i32 => Int(v => *v), Int;
    f64 => Float(v => *v), Float;
    ScalarValue => Scalar(v => v), Scalar;
    CoordRef<kind::Point> => Point(v => v), Point;
    CoordRef<kind::SearchArea> => Area(v => v), Area;
    ColorSource => Color(v => v), Color;
    Option<Count> => Count(v => v.as_ref()), Count;
    Vec<String> => Strings(v => v), Strings;
    Vec<TagName> => Tags(v => v), Tags;
    Vec<TagFilter> => TagFilters(v => v), TagFilters;
    Key => Key(v => Some(*v)), Key;
    Option<Key> => Key(v => *v), OptionalKey;
    Vec<Key> => Keys(v => v), Keys;
    PressInput => Input(v => *v), Input;
    Vec<Action> => Actions(v => v), Actions;
}

/// The fields of a [`FieldKind::Toggle`], on or off as a whole.
pub trait Toggled: Debug {
    fn on(&self) -> Option<&dyn Visit>;
    fn on_mut(&mut self) -> Option<&mut dyn Visit>;
    /// Turns the fields on, at their defaults, or off; a no-op when they
    /// already are.
    fn set_on(&mut self, on: bool);
}

impl<T: Visit + Default> Toggled for Option<T> {
    fn on(&self) -> Option<&dyn Visit> {
        self.as_ref().map(|t| t as &dyn Visit)
    }
    fn on_mut(&mut self) -> Option<&mut dyn Visit> {
        self.as_mut().map(|t| t as &mut dyn Visit)
    }
    fn set_on(&mut self, on: bool) {
        match (on, self.is_some()) {
            (true, false) => *self = Some(T::default()),
            (false, true) => *self = None,
            _ => {}
        }
    }
}

/// A Loop's condition is a toggle.
impl FieldValue for Option<Condition> {
    fn field_ref(&self) -> FieldRef<'_> {
        FieldRef::Toggle(Toggled::on(self))
    }
    fn field_mut(&mut self) -> FieldMut<'_> {
        FieldMut::Toggle(self)
    }
}

/// A press is a mapping of its own fields.
impl FieldValue for Press {
    fn field_ref(&self) -> FieldRef<'_> {
        FieldRef::Nested(self)
    }
    fn field_mut(&mut self) -> FieldMut<'_> {
        FieldMut::Nested(self)
    }
}

/// A name reads as its spelling and edits through [`NameMut`].
impl<K: Kind> FieldValue for EntityName<K> {
    fn field_ref(&self) -> FieldRef<'_> {
        FieldRef::Text(self.as_str())
    }
    fn field_mut(&mut self) -> FieldMut<'_> {
        FieldMut::Name(self.as_mut())
    }
}

/// A variable name reads as its spelling and edits through [`NameMut`].
impl FieldValue for VarName {
    fn field_ref(&self) -> FieldRef<'_> {
        FieldRef::Text(self.as_str())
    }
    fn field_mut(&mut self) -> FieldMut<'_> {
        FieldMut::Name(self.as_mut())
    }
}

impl<T: Visit> FieldValue for Vec<T> {
    fn field_ref(&self) -> FieldRef<'_> {
        FieldRef::Rows(self)
    }
    fn field_mut(&mut self) -> FieldMut<'_> {
        FieldMut::Rows(self)
    }
}

/// String enums that are field values.
macro_rules! enum_field_values {
    ($($T:ty),+ $(,)?) => {
        $(
            impl FieldType for $T {
                const KIND: FieldKind = FieldKind::Enum(<$T>::KEYS);
            }

            impl WireEnum for $T {
                fn wire(&self) -> &'static str {
                    self.as_str()
                }
                fn label(&self) -> &'static str {
                    <$T>::label(*self)
                }
                fn set_wire(&mut self, wire: &str) -> bool {
                    match Self::try_parse(wire) {
                        Some(v) => {
                            *self = v;
                            true
                        }
                        None => false,
                    }
                }
            }

            impl FieldValue for $T {
                fn field_ref(&self) -> FieldRef<'_> {
                    FieldRef::Enum(self)
                }
                fn field_mut(&mut self) -> FieldMut<'_> {
                    FieldMut::Enum(self)
                }
            }
        )+
    };
}

enum_field_values!(
    HorizontalOrder,
    ConditionOperator,
    ItemSortBy,
    ItemSortThen,
    LoopJumpMode,
    MatchGrouping,
    MatchMethod,
    MatchMode,
    MouseButton,
    OcrMatchMode,
    PlaneFlip,
    PressState,
    PromptQuestionKind,
    RepeatMode,
    ScrollDirection,
    VerticalOrder,
    WaitMode,
);

/// `parts`, one after another, as an array of `N` (their total length).
pub const fn concat<const N: usize>(parts: &[&[FieldSpec]]) -> [FieldSpec; N] {
    let mut out = [FieldSpec::new("", "", FieldKind::Text); N];
    let mut i = 0;
    let mut p = 0;
    while p < parts.len() {
        let mut j = 0;
        while j < parts[p].len() {
            out[i] = parts[p][j];
            i += 1;
            j += 1;
        }
        p += 1;
    }
    assert!(i == N, "field list length");
    out
}

/// A struct's field list: `field: (spec)` is one field, `field: [Type]` a
/// flattened struct with its own list, in wire order. Generates [`Fields`]
/// and [`Visit`] for the struct. Its [`Visit::ignores`] is the optional
/// `ignores |value, key| expr` (the struct's own rule), or-ed with the
/// rules of its flattened members.
macro_rules! field_list {
    (
        impl $Struct:ident { $($field:ident: $row:tt),+ $(,)? }
        $(ignores |$value:ident, $key:ident| $ignores:expr)?
    ) => {
        impl Fields for $Struct {
            const FIELDS: &'static [FieldSpec] = field_list!(@rows $($row)+);
        }

        impl Visit for $Struct {
            fn visit<'a>(&'a self, visitor: &mut dyn FnMut(&'static FieldSpec, FieldRef<'a>)) {
                let Self { $($field),+ } = self;
                $(field_list!(@visit visitor, $field, $row);)+
            }

            fn visit_mut<'a>(
                &'a mut self,
                visitor: &mut dyn FnMut(&'static FieldSpec, FieldMut<'a>),
            ) {
                let Self { $($field),+ } = self;
                $(field_list!(@visit_mut visitor, $field, $row);)+
            }

            fn ignores(&self, key: &str) -> bool {
                let Self { $($field),+ } = self;
                $(field_list!(@member_ignores $field, $row, key) ||)+
                    field_list!(@ignores self, key $(, |$value, $key| $ignores)?)
            }
        }
    };
    (@member_ignores $field:ident, ($spec:expr), $key:ident) => {{
        let _ = $field;
        false
    }};
    (@member_ignores $field:ident, [$T:ty], $key:ident) => {
        <$T as Visit>::ignores($field, $key)
    };
    (@ignores $self_:ident, $key_:ident) => {{
        let _ = ($self_, $key_);
        false
    }};
    (@ignores $self_:ident, $key_:ident, |$value:ident, $key:ident| $ignores:expr) => {{
        let ($value, $key) = ($self_, $key_);
        $ignores
    }};
    (@rows $($row:tt)+) => {
        &concat::<{ 0 $(+ field_list!(@len $row))+ }>(&[$(field_list!(@part $row)),+])
    };
    (@len ($spec:expr)) => { 1 };
    (@len [$T:ty]) => { <$T as Fields>::FIELDS.len() };
    (@part ($spec:expr)) => { &[$spec] };
    (@part [$T:ty]) => { <$T as Fields>::FIELDS };
    (@visit $v:ident, $field:ident, ($spec:expr)) => {
        $v(
            {
                const SPEC: &FieldSpec = &$spec;
                SPEC
            },
            FieldValue::field_ref($field),
        )
    };
    (@visit $v:ident, $field:ident, [$T:ty]) => { <$T as Visit>::visit($field, $v) };
    (@visit_mut $v:ident, $field:ident, ($spec:expr)) => {
        $v(
            {
                const SPEC: &FieldSpec = &$spec;
                SPEC
            },
            FieldValue::field_mut($field),
        )
    };
    (@visit_mut $v:ident, $field:ident, [$T:ty]) => { <$T as Visit>::visit_mut($field, $v) };
}

/// [`ActionType::fields`], [`ActionKind::visit`] and [`ActionKind::visit_mut`]:
/// each variant's fields inline, or the struct it boxes.
macro_rules! action_fields {
    ($($Variant:ident $body:tt),+ $(,)?) => {
        impl ActionType {
            /// The fields this type's actions have, in wire order.
            pub const fn fields(self) -> &'static [FieldSpec] {
                match self {
                    $(Self::$Variant => action_fields!(@list $body),)+
                }
            }
        }

        impl ActionKind {
            /// Calls `visitor` with each field's spec and value, in wire order.
            /// Nested actions and rows are one value each; follow them yourself.
            pub fn visit<'a>(&'a self, mut visitor: impl FnMut(&'static FieldSpec, FieldRef<'a>)) {
                let visitor: &mut dyn FnMut(&'static FieldSpec, FieldRef<'a>) = &mut visitor;
                match self {
                    $(action_fields!(@pat $Variant $body data) => {
                        action_fields!(@visit visit, visitor, $body, data)
                    })+
                }
            }

            /// [`Self::visit`], with each value mutable.
            pub fn visit_mut<'a>(
                &'a mut self,
                mut visitor: impl FnMut(&'static FieldSpec, FieldMut<'a>),
            ) {
                let visitor: &mut dyn FnMut(&'static FieldSpec, FieldMut<'a>) = &mut visitor;
                match self {
                    $(action_fields!(@pat $Variant $body data) => {
                        action_fields!(@visit visit_mut, visitor, $body, data)
                    })+
                }
            }

            /// The rules of this action's boxed data and flattened members.
            fn members_ignore(&self, key: &str) -> bool {
                match self {
                    $(action_fields!(@pat $Variant $body data) => {
                        action_fields!(@ignores $body, data, key)
                    })+
                }
            }
        }
    };
    (@ignores { $($field:ident: $row:tt),+ $(,)? }, $data:ident, $key:ident) => {
        $(field_list!(@member_ignores $field, $row, $key) ||)+ false
    };
    (@ignores ($T:ty), $data:ident, $key:ident) => { <$T as Visit>::ignores($data, $key) };
    (@list { $($field:ident: $row:tt),+ $(,)? }) => {{
        const LIST: &[FieldSpec] = field_list!(@rows $($row)+);
        LIST
    }};
    (@list ($T:ty)) => { <$T as Fields>::FIELDS };
    (@pat $Variant:ident { $($field:ident: $row:tt),+ $(,)? } $data:ident) => {
        ActionKind::$Variant { $($field),+ }
    };
    (@pat $Variant:ident ($T:ty) $data:ident) => { ActionKind::$Variant($data) };
    (@visit visit, $v:ident, { $($field:ident: $row:tt),+ $(,)? }, $data:ident) => {{
        $(field_list!(@visit $v, $field, $row);)+
    }};
    (@visit visit_mut, $v:ident, { $($field:ident: $row:tt),+ $(,)? }, $data:ident) => {{
        $(field_list!(@visit_mut $v, $field, $row);)+
    }};
    (@visit $method:ident, $v:ident, ($T:ty), $data:ident) => { <$T as Visit>::$method($data, $v) };
}

use FieldKind::*;

const fn f(key: &'static str, label: &'static str, kind: FieldKind) -> FieldSpec {
    FieldSpec::new(key, label, kind)
}

const NAME: FieldSpec = f("name", "Name", Text).tree();
const SUBACTIONS: FieldSpec = f("subactions", "Actions", Actions);
const ELSE_ACTIONS: FieldSpec = f("elseactions", "Else actions", Actions);

const fn same_key(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

impl ActionType {
    /// This type's actions have the field with wire key `key`.
    pub const fn has_field(self, key: &str) -> bool {
        let fields = self.fields();
        let mut i = 0;
        while i < fields.len() {
            if same_key(fields[i].key, key) {
                return true;
            }
            i += 1;
        }
        false
    }

    /// This type's actions hold child actions.
    pub const fn is_branch(self) -> bool {
        self.has_field(SUBACTIONS.key)
    }

    /// This type's actions can hold an Else branch.
    pub const fn has_else(self) -> bool {
        self.has_field(ELSE_ACTIONS.key)
    }
}
const POINT: ProgramEntityKind = ProgramEntityKind::Point;
const SEARCH_AREA: ProgramEntityKind = ProgramEntityKind::SearchArea;

field_list! {
    impl ConditionClause {
        left: (f("left", "Left", Value).needed()),
        operator: (f("operator", "Operator", Enum(ConditionOperator::KEYS))),
        right: (f("right", "Right", Value).needed()),
    }
    ignores |clause, key| key == "right" && clause.operator.is_unary()
}

field_list! {
    impl Condition {
        match_mode: (f("match", "Match", Enum(MatchMode::KEYS)).tree()),
        clauses: (f("clauses", "Clauses", Rows(ConditionClause::FIELDS)).needed().tip()),
    }
}

field_list! {
    impl WaitTilFoundConfig {
        repeat_mode: (f("repeatmode", "Wait mode", Enum(RepeatMode::KEYS)).tip()),
        wait_til_found_seconds: (f(
            "waittilfoundseconds",
            "Wait seconds",
            Bounded(Bounded::WAIT_SECONDS),
        )
        .unit("s")),
        wait_til_found_interval_ms: (f(
            "waittilfoundintervalms",
            "Interval ms",
            Bounded(Bounded::WAIT_INTERVAL),
        )
        .unit("ms")),
        max_iterations: (f("maxiterations", "Max iterations", Bounded(Bounded::MAX_ITERATIONS))),
    }
    ignores |wait, key| match key {
        "waittilfoundseconds" | "waittilfoundintervalms" => !wait.uses_timing(),
        "maxiterations" => !wait.uses_max_iterations(),
        _ => false,
    }
}

field_list! {
    impl CoordinateOutputs {
        output_x_variable: (f("outputxvariable", "Output X", Output(BindingRole::OutputX))),
        output_y_variable: (f("outputyvariable", "Output Y", Output(BindingRole::OutputY))),
    }
}

field_list! {
    impl MatchOrder {
        grouping: (f("grouping", "Grouping", Enum(MatchGrouping::KEYS))),
        horizontal: (f("horizontal", "Horizontal", Enum(HorizontalOrder::KEYS))),
        vertical: (f("vertical", "Vertical", Enum(VerticalOrder::KEYS))),
    }
}

field_list! {
    impl DetectionBranch {
        wait: [WaitTilFoundConfig],
        coords: [CoordinateOutputs],
        order: [MatchOrder],
        subactions: (SUBACTIONS),
        else_actions: (ELSE_ACTIONS),
    }
}

field_list! {
    impl ImageSearchData {
        name: (NAME.required()),
        targets: (f("targets", "Items", Refs(EntityKind::Of(ProgramEntityKind::Item))).tree()),
        target_tags: (f("targettags", "Tags", TagFilters).tree()),
        search_area: (f("searcharea", "Search area", Coord(SEARCH_AREA)).needed().tip()),
        tolerance: (f("tolerance", "Tolerance", Bounded(Bounded::MATCH_TOLERANCE)).tip()),
        blur: (f("blur", "Blur", Bounded(Bounded::BLUR)).tip()),
        match_scale_percent: (f(
            "matchscalepercent",
            "Match scale",
            Bounded(Bounded::MATCH_SCALE_PERCENT),
        )
        .unit("%")),
        match_method: (f("matchmethod", "Method", Enum(MatchMethod::KEYS)).tip()),
        plane_flip: (f("planeflip", "Plane flip", Enum(PlaneFlip::KEYS))),
        sort_by: (f("sortby", "Sort by", Enum(ItemSortBy::KEYS))),
        sort_then: (f("sortthen", "Then", Enum(ItemSortThen::KEYS))),
        tag_priority: (f("tagpriority", "Tag priority", Tags)),
        detection: [DetectionBranch],
    }
    ignores |search, key| match key {
        "sortthen" => search.sort_by == ItemSortBy::Manual,
        "tagpriority" => search.sort_by != ItemSortBy::Tags,
        _ => false,
    }
}

field_list! {
    impl OcrData {
        name: (NAME),
        target: (f("target", "Target", Text).tree()),
        search_area: (f("searcharea", "Search area", Coord(SEARCH_AREA)).needed().tip()),
        output_variable: (f("outputvariable", "Output variable", Output(BindingRole::Output))),
        match_mode: (f("matchmode", "Match", Enum(OcrMatchMode::KEYS))),
        case_sensitive: (f("casesensitive", "Case sensitive", Bool)),
        blur: (f("blur", "Blur", Bounded(Bounded::BLUR))),
        min_threshold: (f("minthreshold", "Min threshold", Bounded(Bounded::OCR_THRESHOLD))),
        resize: (f("resize", "Resize", Bounded(Bounded::OCR_RESIZE))),
        grayscale: (f("grayscale", "Grayscale", Bool)),
        threshold_otsu: (f("thresholdotsu", "Auto black/white cutoff", Bool)),
        threshold_invert: (f("thresholdinvert", "Invert light/dark", Bool)),
        detection: [DetectionBranch],
    }
}

field_list! {
    impl FindPixelData {
        name: (NAME),
        search_area: (f("searcharea", "Search area", Coord(SEARCH_AREA)).needed().tip()),
        target_color: (f("targetcolor", "Target color", Color).needed().tree()),
        color_tolerance: (f(
            "colortolerance",
            "Color tolerance",
            Bounded(Bounded::COLOR_TOLERANCE),
        )
        .unit("%")
        .tip()),
        detection: [DetectionBranch],
    }
}

field_list! {
    impl ListColumn {
        source: (f("source", "Source", Text)),
        output_var: (f("outputvar", "Output var", Output(BindingRole::Output))),
        is_file: (f("isfile", "Is file", Bool)),
        skip_blank_lines: (f("skipblanklines", "Skip blank lines", Bool)),
    }
}

field_list! {
    impl VariableAssignment {
        variable_name: (f("variablename", "Variable", Output(BindingRole::Value)).needed().tree()),
        value: (f("value", "Value", Value).tree()),
    }
}

field_list! {
    impl NavChords {
        up: (f("chordup", "Chord up", Keys).needed()),
        down: (f("chorddown", "Chord down", Keys).needed()),
        left: (f("chordleft", "Chord left", Keys).needed()),
        right: (f("chordright", "Chord right", Keys).needed()),
        select: (f("chordselect", "Chord select", Keys).needed()),
        back: (f("chordback", "Chord back", Keys)),
    }
}

field_list! {
    impl NavOptions {
        wrap_edges: (f("wrapedges", "Wrap edges", Bool)),
        move_cursor_with_nav: (f("movecursorwithnav", "Move cursor with nav", Bool)),
        smooth: (f("smooth", "Smooth", Bool)),
        pass_through: (f("passthrough", "Pass through", Bool)),
        hold_repeat: (f("holdrepeat", "Hold repeat", Bool)),
    }
}

/// The keys a [`PressInput`] is written under.
const PRESS_INPUTS: [FieldSpec; 2] = [
    f("key", "Key", Key),
    f("button", "Button", Enum(MouseButton::KEYS)),
];

field_list! {
    impl Press {
        input: (f("input", "Input", OneOf(&PRESS_INPUTS)).required().tree()),
        state: (f("state", "State", Enum(PressState::KEYS)).tree()),
    }
}

field_list! {
    impl NavInputs {
        atlas: (f("inatlas", "In atlas", Text)),
        row: (f("inrow", "In row", Text)),
        col: (f("incol", "In col", Text)),
        collection: (f("incollection", "In collection", Text)),
    }
}

field_list! {
    impl NavOutputs {
        output_ref: (f("outputref", "Output ref", Output(BindingRole::Ref))),
        output_atlas: (f("outputatlas", "Output atlas", Output(BindingRole::Atlas))),
        output_row: (f("outputrow", "Output row", Output(BindingRole::Row))),
        output_col: (f("outputcol", "Output col", Output(BindingRole::Col))),
        output_collection: (f(
            "outputcollection",
            "Output collection",
            Output(BindingRole::Collection),
        )),
    }
}

field_list! {
    impl NavigateSelectData {
        program: (f("program", "Program", Ref(EntityKind::Program)).tree()),
        atlas: (f("atlas", "Atlas", Ref(EntityKind::Of(ProgramEntityKind::Atlas))).tree()),
        chords: [NavChords],
        options: [NavOptions],
        select: (f("select", "Select", Nested(<Press as Fields>::FIELDS))),
        inputs: [NavInputs],
        outputs: [NavOutputs],
        subactions: (SUBACTIONS),
    }
}

action_fields! {
    Loop {
        // Count first: its pill leads the row.
        count: (f("count", "Count", Count).tree()),
        name: (NAME.required()),
        condition: (f("condition", "While", Toggle(<Condition as Fields>::FIELDS)).tip()),
        subactions: (SUBACTIONS),
    },
    Conditional {
        name: (NAME),
        condition: [Condition],
        subactions: (SUBACTIONS),
        else_actions: (ELSE_ACTIONS),
    },
    ImageSearch(ImageSearchData),
    Ocr(OcrData),
    FindPixel(FindPixelData),
    ForEachRow {
        name: (NAME),
        sources: (f("sources", "Sources", Rows(ListColumn::FIELDS)).tree()),
        start_row: (f("startrow", "Start row", NumberExpr).tip()),
        end_row: (f("endrow", "End row", NumberExpr).tip()),
        subactions: (SUBACTIONS),
    },
    ForEachCell {
        name: (NAME),
        cells: (f("cells", "Cells", Coord(SEARCH_AREA)).needed().tip()),
        subactions: (SUBACTIONS),
    },
    Wait {
        mode: (f("waitmode", "Mode", Enum(WaitMode::KEYS))),
        time: (f("time", "Time (ms)", NumberExpr).unit("ms").tree()),
        message: (f("message", "Message", Text).tree()),
        continue_key: (f("continuekey", "Continue keys", Keys).needed().tree()),
        pass_through: (f("passthrough", "Pass through", Bool)),
    },
    Prompt {
        message: (f("message", "Message", Text).tree()),
        questions: (f("questions", "Questions", Rows(PromptQuestion::FIELDS)).needed().tree()),
    },
    Move {
        point: (f("point", "Point", Coord(POINT)).needed().tree()),
        smooth: (f("smooth", "Smooth", Bool).tip()),
        smooth_low: (f("smoothlow", "Smooth low", Bounded(Bounded::SMOOTH_LOW)).tip()),
        smooth_high: (f("smoothhigh", "Smooth high", Bounded(Bounded::SMOOTH_HIGH)).tip()),
        smooth_delay_ms: (f(
            "smoothdelayms",
            "Smooth delay ms",
            Bounded(Bounded::SMOOTH_DELAY),
        )
        .unit("ms")
        .tip()),
    },
    Press(Press),
    Scroll {
        direction: (f("direction", "Direction", Enum(ScrollDirection::KEYS)).tree()),
    },
    Type {
        text: (f("text", "Text", Text).tree()),
        delay_ms: (f("delayms", "Delay ms", Bounded(Bounded::TYPE_DELAY)).unit("ms").tip()),
    },
    SetVariable {
        assignments: (f("assignments", "Assignments", Rows(VariableAssignment::FIELDS)).needed().tree()),
    },
    SaveVariable {
        variable_name: (f("variablename", "Variable", Text).required().needed().tree()),
        destination: (f("destination", "Destination", Text).needed().tree()),
        append: (f("append", "Append", Bool).tree()),
        append_newline: (f("appendnewline", "Append newline", Bool)),
    },
    FocusWindow {
        process_path: (f("processpath", "App", Text).needed().tip()),
        window_title: (f("windowtitle", "Window title", Text).needed().tree()),
        previous: (f("previous", "Previous window", Bool).tree()),
    },
    RunMacro {
        macro_name: (f("macroname", "Macro", Ref(EntityKind::Macro)).needed().tree()),
    },
    NavigateKey {
        name: (f("name", "Name", Text)),
        chord: (f("chord", "Chord", Keys).needed().tree()),
        exit: (f("exit", "Exit", Bool).tree()),
        subactions: (SUBACTIONS),
    },
    LoopJump {
        mode: (f("mode", "Mode", Enum(LoopJumpMode::KEYS)).required().tree()),
    },
    NavigateSelect(NavigateSelectData),
}

impl ActionKind {
    /// The field with wire key `key` is one this action's mode does not use:
    /// the executor never reads it, the editor hides it, and validate skips
    /// it. The action's own rules, then those of its data and flattened
    /// members.
    pub fn ignores(&self, key: &str) -> bool {
        self.own_ignores(key) || self.members_ignore(key)
    }

    fn own_ignores(&self, key: &str) -> bool {
        match self {
            Self::Wait {
                mode: WaitMode::Timed,
                ..
            } => matches!(key, "message" | "continuekey" | "passthrough"),
            Self::Wait {
                mode: WaitMode::ContinueKey,
                ..
            } => key == "time",
            Self::FocusWindow { previous: true, .. } => {
                matches!(key, "processpath" | "windowtitle")
            }
            Self::Move { smooth: false, .. } => {
                matches!(key, "smoothlow" | "smoothhigh" | "smoothdelayms")
            }
            _ => false,
        }
    }
}

const VARIABLE_DECL_FIELDS: &[FieldSpec] = &[
    f("name", "Name", Text),
    f("type", "Type", Enum(VariableType::KEYS)),
    f("initialvalue", "Initial value", Text),
    f("description", "Description", Text),
];

/// Fields of the macro document around the root action.
pub const MACRO_FIELDS: &[FieldSpec] = &[
    f("name", "Name", Text).required(),
    f("root", "Root", Action).required(),
    f("globaldelay", "Global delay", Number),
    f("keyboarddelay", "Keyboard delay", Number),
    f("mousedelay", "Mouse delay", Number),
    f("hotkey", "Hotkey", Keys),
    f(
        "hotkey_trigger",
        "Hotkey trigger",
        Enum(crate::HotkeyTrigger::KEYS),
    ),
    f("tags", "Tags", Tags),
    f("variables", "Variables", Rows(VARIABLE_DECL_FIELDS)),
];

/// Fields every action may carry beside its type's own.
pub const ACTION_COMMON_FIELDS: &[FieldSpec] = &[
    f("disabled", "Disabled", Bool),
    f("elseenabled", "Else enabled", Bool),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// Every bounded number is advertised with its range somewhere.
    #[test]
    fn every_bounded_field_has_a_field() {
        for b in Bounded::ALL {
            let used = ActionType::ALL
                .iter()
                .flat_map(|t| t.fields())
                .any(|f| f.kind == Bounded(*b));
            assert!(used, "{b:?} has no field");
        }
    }

    /// Both visits walk the type's spec list, in order.
    #[test]
    fn visits_walk_the_spec_list() {
        for &t in ActionType::ALL {
            let spec: Vec<_> = t.fields().iter().map(|f| f.key).collect();
            let mut kind = ActionKind::blank(t);
            let mut seen = Vec::new();
            kind.visit(|f, _| seen.push(f.key));
            assert_eq!(seen, spec, "{t:?} visit");
            let mut seen = Vec::new();
            kind.visit_mut(|f, _| seen.push(f.key));
            assert_eq!(seen, spec, "{t:?} visit_mut");
        }
    }

    #[test]
    fn visit_mut_sets_through_the_field() {
        let mut kind = ActionKind::blank(ActionType::Press);
        kind.visit_mut(|f, v| match (f.key, v) {
            ("state", FieldMut::Enum(e)) => {
                assert!(!e.set_wire("nope"));
                assert!(e.set_wire("up"));
            }
            ("input", FieldMut::Input(input)) => *input = PressInput::Key(Key::A),
            _ => {}
        });
        let mut state = None;
        kind.visit(|f, v| {
            if let ("state", FieldRef::Enum(s)) = (f.key, v) {
                state = Some(s.wire());
            }
        });
        assert_eq!(state, Some(PressState::Up.as_str()));
        assert_eq!(
            kind,
            ActionKind::Press(Press::new(PressInput::Key(Key::A), PressState::Up))
        );
    }

    #[test]
    fn field_spec_finds_fields_and_row_fields() {
        assert_eq!(crate::field_spec!(Move, "smoothlow").label, "Smooth low");
        assert_eq!(
            crate::field_spec!(in PromptQuestion, "variablename").label,
            "Variable"
        );
        assert_eq!(
            crate::field_spec!(bounded in WaitTilFoundConfig, "maxiterations").label,
            "Max iterations"
        );
    }

    #[test]
    fn keys_are_unique_within_a_type() {
        for &t in ActionType::ALL {
            let mut keys: Vec<_> = t.fields().iter().flat_map(FieldSpec::wire_keys).collect();
            keys.extend(ACTION_COMMON_FIELDS.iter().flat_map(FieldSpec::wire_keys));
            let n = keys.len();
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), n, "{t:?} repeats a key");
        }
    }
}
