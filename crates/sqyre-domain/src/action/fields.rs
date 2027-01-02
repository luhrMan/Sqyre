//! One field table per action type: what fields an action has, their wire
//! key, label, kind and where they show.
//!
//! Every consumer that needs an action's fields (the YAML check, YAML
//! completions, and later bindings, references, validate, pills and the
//! editor) reads [`ActionType::fields`] instead of matching on kinds, and
//! reaches the values through [`Visit::visit`] / [`Visit::visit_mut`].
//!
//! A saved struct's list is read from the struct by `#[derive(Fields)]`,
//! which also gives each field a [`FieldId`] and asks the struct's
//! [`Unused`] rule which fields go unused. Every action variant holds its
//! own struct, and [`ActionKind`]'s [`Visit`] is its struct's. Every list's
//! visits destructure the value without `..`: a field missing from its
//! list does not compile.

#![deny(clippy::wildcard_enum_match_arm)]

use crate::Conditional;
use crate::FocusWindow;
use crate::ForEachCell;
use crate::ForEachRow;
use crate::Loop;
use crate::LoopJump;
use crate::Move;
use crate::NavigateKey;
use crate::Prompt;
use crate::RunMacro;
use crate::SaveVariable;
use crate::Scroll;
use crate::SetVariable;
use crate::Type;
use crate::Wait;
use std::fmt::Debug;
use std::marker::PhantomData;
use std::num::NonZeroU32;
use std::ops::Deref;
use std::sync::LazyLock;

use super::model::{
    Action, ActionKind, ConditionOperator, FindPixel, HorizontalOrder, ImageSearch, ItemSortBy,
    ItemSortThen, LoopJumpMode, MatchGrouping, MatchMethod, MatchMode, MouseButton, NavigateSelect,
    Ocr, PressState, PromptQuestionKind, RepeatMode, ScrollDirection, VerticalOrder, WaitMode,
};
use super::press::Press;
use crate::variables::VariableType;
use crate::{
    kind, ActionType, BindingRole, Bounded, ColorSource, CoordRef, Count, EntityKind, EntityName,
    FollowPath, ItemRef, Key, Kind, MonitorSlot, NameMut, NewValues, OcrMatchMode, PlaneFlip,
    ProgramEntityKind, Rgb, ScalarValue, TagFilter, TagName,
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
    pub side: FormSide,
    /// The titled section of the form this field is in, or empty for none.
    pub section: &'static str,
    /// Unit a number's value is shown with outside the editor (`ms`, `%`).
    pub unit: Option<&'static str>,
}

/// What a field holds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FieldKind {
    Text,
    Bool,
    /// One of these choices, written as its wire string.
    Enum(&'static [Choice]),
    /// Number, text, true/false or nothing; text that looks like arithmetic
    /// must evaluate.
    Value,
    /// Number, or text that evaluates to one (an expression or variable).
    NumberExpr,
    Number,
    /// Number limited to the range.
    Bounded(Bounded),
    /// A whole number from 1.
    Positive,
    /// One of the desktop's monitors, by its number from 1.
    Monitor,
    /// An opaque colour, or unset for the default.
    FixedColor,
    /// A colour kept as the text it was written as (a setting's), or empty
    /// for the default.
    HexColor,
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
    /// Tags ([`TagName`]s) of what is of this kind.
    Tags(EntityKind),
    /// Image Search tag filters ([`TagFilter`]s).
    TagFilters,
    /// Rows, each with these fields.
    Rows(&'static [FieldSpec]),
    /// A mapping whose keys are of this kind and whose values have these
    /// fields.
    Keyed(MapKey, &'static [FieldSpec]),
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

impl FieldKind {
    /// `kind`, which must be written under keys other than the field's own
    /// (a [`FieldKind::OneOf`] or a [`FieldKind::Toggle`]): what a field
    /// flattened through a serde `with` module is. Any other kind fails
    /// const evaluation.
    pub const fn written_under_other_keys(kind: Self) -> Self {
        match kind.alternatives() {
            Some(_) => kind,
            None => panic!("a field flattened through `with` must be a OneOf or a Toggle"),
        }
    }

    /// The fields written in this field's place, each under its own key: a
    /// [`FieldKind::OneOf`]'s alternatives or a [`FieldKind::Toggle`]'s
    /// fields. `None` for a field written under its own key.
    pub const fn alternatives(self) -> Option<&'static [FieldSpec]> {
        match self {
            Self::OneOf(fields) | Self::Toggle(fields) => Some(fields),
            Self::Text
            | Self::Bool
            | Self::Enum(_)
            | Self::Value
            | Self::NumberExpr
            | Self::Number
            | Self::Bounded(_)
            | Self::Positive
            | Self::Monitor
            | Self::FixedColor
            | Self::HexColor
            | Self::Ref(_)
            | Self::Color
            | Self::Count
            | Self::Coord(_)
            | Self::Refs(_)
            | Self::Output(_)
            | Self::Key
            | Self::Keys
            | Self::Tags(_)
            | Self::TagFilters
            | Self::Rows(_)
            | Self::Keyed(..)
            | Self::Nested(_)
            | Self::Action
            | Self::Actions => None,
        }
    }

    /// The fields this field's value holds: a row's, a keyed entry's, a
    /// nested mapping's, or its [`Self::alternatives`]. `None` for a single
    /// value, and for actions, whose fields are their type's.
    pub const fn inner(self) -> Option<&'static [FieldSpec]> {
        match self {
            Self::Rows(fields) | Self::Keyed(_, fields) | Self::Nested(fields) => Some(fields),
            Self::OneOf(_) | Self::Toggle(_) => self.alternatives(),
            Self::Text
            | Self::Bool
            | Self::Enum(_)
            | Self::Value
            | Self::NumberExpr
            | Self::Number
            | Self::Bounded(_)
            | Self::Positive
            | Self::Monitor
            | Self::FixedColor
            | Self::HexColor
            | Self::Ref(_)
            | Self::Color
            | Self::Count
            | Self::Coord(_)
            | Self::Refs(_)
            | Self::Output(_)
            | Self::Key
            | Self::Keys
            | Self::Tags(_)
            | Self::TagFilters
            | Self::Action
            | Self::Actions => None,
        }
    }

    /// Whether this field's value is written as a list.
    pub const fn is_list(self) -> bool {
        match self {
            Self::Refs(_)
            | Self::Keys
            | Self::Tags(_)
            | Self::TagFilters
            | Self::Rows(_)
            | Self::Actions => true,
            Self::Text
            | Self::Bool
            | Self::Enum(_)
            | Self::Value
            | Self::NumberExpr
            | Self::Number
            | Self::Bounded(_)
            | Self::Positive
            | Self::Monitor
            | Self::FixedColor
            | Self::HexColor
            | Self::Ref(_)
            | Self::Color
            | Self::Count
            | Self::Coord(_)
            | Self::Output(_)
            | Self::Key
            | Self::Keyed(..)
            | Self::Nested(_)
            | Self::OneOf(_)
            | Self::Toggle(_)
            | Self::Action => false,
        }
    }
}

/// One value of a [`FieldKind::Enum`] field: what is written, and what the
/// UI shows. Built only from a string enum's variants (`CHOICES`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    pub wire: &'static str,
    pub label: &'static str,
}

/// What the keys of a [`FieldKind::Keyed`] mapping are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapKey {
    /// The name of each entity of this kind, which is written only as the
    /// key.
    Name(EntityKind),
    /// A screen resolution, `1920x1080`.
    Resolution,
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

/// Which side of its form a field is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FormSide {
    Basic,
    /// In the Advanced block.
    Advanced,
    /// On neither: it is saved and checked as any field, and set elsewhere.
    Nowhere,
}

impl FieldSpec {
    /// Whether a form shows this field, on either side.
    pub fn in_form(&self) -> bool {
        self.side != FormSide::Nowhere
    }

    /// Whether this is the name of the action whose field it is.
    pub fn is_name(&self) -> bool {
        self.key == "name"
    }

    /// The keys this field is written under: its own, or for a
    /// [`FieldKind::OneOf`] each of its alternatives'.
    pub fn wire_keys(&self) -> Vec<&'static str> {
        match self.kind.alternatives() {
            Some(fields) => fields.iter().flat_map(FieldSpec::wire_keys).collect(),
            None => vec![self.key],
        }
    }

    /// The spec a mapping key `key` is checked against, when this field is
    /// written under it: the field itself, or a field of a
    /// [`FieldKind::OneOf`] or [`FieldKind::Toggle`].
    pub fn written_as(&'static self, key: &str) -> Option<&'static FieldSpec> {
        match self.kind.alternatives() {
            Some(fields) => fields.iter().find_map(|inner| inner.written_as(key)),
            None => (self.key == key).then_some(self),
        }
    }
}

/// A struct whose fields have a spec list.
pub trait Fields {
    /// The struct's fields, in wire order.
    const FIELDS: &'static [FieldSpec];
}

/// One field of `T`: the constant `#[derive(Fields)]` emits for it, named
/// after the field in capitals (`WaitTilFoundConfig::MAX_ITERATIONS`), so a
/// misspelled field does not compile. It derefs to the field's spec, so it
/// passes wherever a spec does (`action.kind.ignores(&Wait::MESSAGE)`).
pub struct FieldId<T> {
    spec: &'static FieldSpec,
    owner: PhantomData<fn() -> T>,
}

impl<T> FieldId<T> {
    /// The id of `spec`, one of `T`'s fields. Only the derive calls this.
    #[doc(hidden)]
    pub const fn new(spec: &'static FieldSpec) -> Self {
        Self {
            spec,
            owner: PhantomData,
        }
    }

    pub const fn spec(self) -> &'static FieldSpec {
        self.spec
    }
}

impl<T> Clone for FieldId<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for FieldId<T> {}

/// Two ids of one type's fields are the same field when their keys are.
impl<T> PartialEq for FieldId<T> {
    fn eq(&self, other: &Self) -> bool {
        self.spec.key == other.spec.key
    }
}

impl<T> Eq for FieldId<T> {}

impl<T> Debug for FieldId<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "FieldId({})", self.spec.key)
    }
}

impl<T> Deref for FieldId<T> {
    type Target = FieldSpec;
    fn deref(&self) -> &FieldSpec {
        self.spec
    }
}

/// A type's own rule for which of its fields its other fields make unused:
/// the executor never reads one, the editor hides it, and validate skips
/// it. Every `#[derive(Fields)]` type implements it; one with no rule
/// writes `impl Unused for T {}`. Rules of flattened members are theirs,
/// not this type's.
#[diagnostic::on_unimplemented(
    message = "`{Self}` has no `Unused` rule",
    label = "`#[derive(Fields)]` asks this type which of its fields are unused",
    note = "write `impl Unused for {Self} {{}}` when none of its fields ever is"
)]
pub trait Unused: Sized {
    fn unused(&self, field: FieldId<Self>) -> bool {
        let _ = field;
        false
    }
}

/// Pairs each field's spec with its value, in wire order.
pub trait Visit: Debug {
    fn visit<'a>(&'a self, visitor: &mut dyn FnMut(&'static FieldSpec, FieldRef<'a>));
    fn visit_mut<'a>(&'a mut self, visitor: &mut dyn FnMut(&'static FieldSpec, FieldMut<'a>));
    /// `field` is unused in this value: its own [`Unused`] rule, or one of
    /// its flattened members'.
    fn ignores(&self, field: &FieldSpec) -> bool;
    /// `field`, an advanced one, holds something else than in a new value
    /// of this type, as `new` has it. Always `false` for a field that is not
    /// advanced. Ask an action through its [`ActionKind`], which knows what a
    /// new one has.
    fn changed(&self, field: &FieldSpec, new: &NewValues) -> bool;
}

/// Compares two values of one type by an advanced field.
/// `#[derive(Fields)]` implements it.
pub trait Differs {
    /// `field`, an advanced one, holds something else here than in `new`;
    /// a name in another case is the same name.
    /// Always `false` for a field that is not advanced.
    fn differs(&self, new: &Self, field: &FieldSpec) -> bool;
}

/// The rows of a [`FieldKind::Rows`] field.
pub trait RowList: Debug {
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    fn row(&self, i: usize) -> &dyn Visit;
    fn row_mut(&mut self, i: usize) -> &mut dyn Visit;
    /// Adds an empty row at the end.
    fn add(&mut self);
    /// Takes row `i` out.
    fn remove(&mut self, i: usize);
}

impl<T: Visit + Default> RowList for Vec<T> {
    fn len(&self) -> usize {
        <[T]>::len(self)
    }
    fn row(&self, i: usize) -> &dyn Visit {
        &self[i]
    }
    fn row_mut(&mut self, i: usize) -> &mut dyn Visit {
        &mut self[i]
    }
    fn add(&mut self) {
        self.push(T::default());
    }
    fn remove(&mut self, i: usize) {
        Vec::remove(self, i);
    }
}

/// The rows of a [`FieldKind::Keyed`] field, in key order.
pub trait KeyedRows: Debug {
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Row `i`'s key, as written.
    fn key(&self, i: usize) -> String;
    fn row(&self, i: usize) -> &dyn Visit;
    fn row_mut(&mut self, i: usize) -> &mut dyn Visit;
}

/// A [`FieldKind::OneOf`] value: which alternative it holds, and that
/// alternative's value. `#[derive(Fields)]` on an enum of alternatives
/// implements it.
pub trait Chosen: Debug {
    fn chosen(&self) -> (&'static FieldSpec, FieldRef<'_>);
    fn chosen_mut(&mut self) -> (&'static FieldSpec, FieldMut<'_>);
}

/// A field's type: the kind a `#[derive(Fields)]` field of it has unless it
/// gives its own, the unit its value shows with, and how [`Visit`] hands
/// out its value. A type that is no one kind (a variable name, which is
/// set or read) is no field type: its fields give `kind` or `output`.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a field type",
    label = "this field's type has no `FieldType`",
    note = "implement `FieldType` for it, give the field a `kind` or `output` its type takes (a variable name: `output = ..` when the action sets it, `kind = Text` when it reads it), or mark it `#[field(skip)]` if it is not saved"
)]
pub trait FieldType {
    /// The field's kind.
    const KIND: FieldKind;
    /// The unit the value shows with outside the editor (`ms`, `%`).
    const UNIT: Option<&'static str> = None;
    fn field_ref(&self) -> FieldRef<'_>;
    fn field_mut(&mut self) -> FieldMut<'_>;
}

macro_rules! field_types {
    ($($T:ty => $kind:expr, $Ref:ident($r:pat => $read:expr), $Mut:ident($m:pat => $write:expr);)+) => {
        $(impl FieldType for $T {
            const KIND: FieldKind = $kind;
            fn field_ref(&self) -> FieldRef<'_> {
                let $r = self;
                FieldRef::$Ref($read)
            }
            fn field_mut(&mut self) -> FieldMut<'_> {
                let $m = self;
                FieldMut::$Mut($write)
            }
        })+
    };
}

field_types! {
    String => FieldKind::Text, Text(v => v), Text(v => v);
    bool => FieldKind::Bool, Bool(v => *v), Bool(v => v);
    Option<bool> => FieldKind::Bool, OptionalBool(v => *v), OptionalBool(v => v);
    i32 => FieldKind::Number, Number(v => v.number_ref()), Number(v => v.number_mut());
    u8 => FieldKind::Number, Number(v => v.number_ref()), Number(v => v.number_mut());
    f64 => FieldKind::Number, Number(v => v.number_ref()), Number(v => v.number_mut());
    Option<f64> => FieldKind::Number, Number(v => v.number_ref()), Number(v => v.number_mut());
    NonZeroU32 => FieldKind::Positive, Positive(v => v.get()), Positive(v => v);
    MonitorSlot => FieldKind::Monitor, Monitor(v => *v), Monitor(v => v);
    Option<NonZeroU32> => FieldKind::Positive,
        OptionalPositive(v => v.map(NonZeroU32::get)), OptionalPositive(v => v);
    ScalarValue => FieldKind::Value, Value(v => v), Value(v => v);
    CoordRef<kind::Point> => FieldKind::Coord(ProgramEntityKind::Point), Point(v => v), Point(v => v);
    CoordRef<kind::SearchArea> => FieldKind::Coord(ProgramEntityKind::SearchArea),
        Area(v => v), Area(v => v);
    CoordRef<kind::MousePath> => FieldKind::Coord(ProgramEntityKind::MousePath),
        Path(v => v), Path(v => v);
    ColorSource => FieldKind::Color, Color(v => v), Color(v => v);
    Option<Count> => FieldKind::Count, Count(v => v.as_ref()), Count(v => v);
    Vec<ItemRef> => FieldKind::Refs(EntityKind::Of(ProgramEntityKind::Item)),
        ItemRefs(v => v), ItemRefs(v => v);
    Vec<TagName> => FieldKind::Tags(EntityKind::Of(ProgramEntityKind::Item)),
        Tags(v => v), Tags(v => v);
    Vec<TagFilter> => FieldKind::TagFilters, TagFilters(v => v), TagFilters(v => v);
    Key => FieldKind::Key, Key(v => *v), Key(v => v);
    Option<Key> => FieldKind::Key, OptionalKey(v => *v), OptionalKey(v => v);
    Vec<Key> => FieldKind::Keys, Keys(v => v), Keys(v => v);
    Option<Rgb> => FieldKind::FixedColor, FixedColor(v => *v), FixedColor(v => v);
    Press => FieldKind::Nested(<Press as Fields>::FIELDS), Nested(v => v), Nested(v => v);
    Action => FieldKind::Action, Action(v => v), Action(v => v);
    Vec<Action> => FieldKind::Actions, Actions(v => v), Actions(v => v);
}

/// An entity name is a reference to its kind, for the kinds a field may
/// name ([`Referable`](crate::Referable)).
#[diagnostic::do_not_recommend]
impl<K: crate::Referable> FieldType for EntityName<K> {
    const KIND: FieldKind = FieldKind::Ref(K::KIND);
    fn field_ref(&self) -> FieldRef<'_> {
        FieldRef::Ref(self.as_str(), K::KIND)
    }
    fn field_mut(&mut self) -> FieldMut<'_> {
        FieldMut::Ref(self.as_mut(), K::KIND)
    }
}

#[diagnostic::do_not_recommend]
impl<T: Fields + Visit + Default> FieldType for Vec<T> {
    const KIND: FieldKind = FieldKind::Rows(T::FIELDS);
    fn field_ref(&self) -> FieldRef<'_> {
        FieldRef::Rows(self)
    }
    fn field_mut(&mut self) -> FieldMut<'_> {
        FieldMut::Rows(self)
    }
}

/// Fields on or off together.
#[diagnostic::do_not_recommend]
impl<T: Fields + Visit + Default> FieldType for Option<T> {
    const KIND: FieldKind = FieldKind::Toggle(T::FIELDS);
    fn field_ref(&self) -> FieldRef<'_> {
        FieldRef::Toggle(Toggled::on(self))
    }
    fn field_mut(&mut self) -> FieldMut<'_> {
        FieldMut::Toggle(self)
    }
}

/// A string enum field's value, read and set by its wire string.
pub trait WireEnum: Debug {
    fn wire(&self) -> &'static str;
    /// The name the UI shows.
    fn label(&self) -> &'static str;
    /// Every value it may hold, in its enum's order.
    fn choices(&self) -> &'static [Choice];
    /// Sets the value named `wire`; `false` (and no change) when no value has it.
    fn set_wire(&mut self, wire: &str) -> bool;
    /// The stored word, when it names none of the choices and is kept as it
    /// is (a setting's).
    fn unknown(&self) -> Option<&str> {
        None
    }
}

/// One field's value, borrowed, with what its kind says about it. Each
/// variant is one [`FieldKind`] over one way of holding it, so a match over
/// the value alone is the match over the kind.
#[derive(Debug, Clone, Copy)]
pub enum FieldRef<'a> {
    Text(&'a str),
    /// A name that is no reference: an entity's own, or a variable the
    /// action reads.
    Name(&'a str),
    /// The name of an entity of this kind.
    Ref(&'a str, EntityKind),
    /// The name of a variable the action sets, in this role.
    Output(&'a str, BindingRole),
    Bool(bool),
    /// A yes/no that may be unset.
    OptionalBool(Option<bool>),
    Number(NumberRef),
    /// A number limited to the range.
    Bounded(NumberRef, Bounded),
    /// A whole number from 1.
    Positive(u32),
    Monitor(MonitorSlot),
    /// A whole number from 1, or unset.
    OptionalPositive(Option<u32>),
    /// Number, text, true/false or nothing.
    Value(&'a ScalarValue),
    /// A number, or text that evaluates to one.
    NumberExpr(&'a ScalarValue),
    Point(&'a CoordRef<kind::Point>),
    Area(&'a CoordRef<kind::SearchArea>),
    Path(&'a CoordRef<kind::MousePath>),
    Color(&'a ColorSource),
    Count(Option<&'a Count>),
    ItemRefs(&'a [ItemRef]),
    Tags(&'a [TagName]),
    TagFilters(&'a [TagFilter]),
    /// One of its enum's [`WireEnum::choices`].
    Enum(&'a dyn WireEnum),
    Key(Key),
    /// A key that may be unrecorded.
    OptionalKey(Option<Key>),
    Keys(&'a [Key]),
    FixedColor(Option<Rgb>),
    HexColor(&'a str),
    /// A [`FieldKind::OneOf`]: the alternative it holds.
    OneOf(&'a dyn Chosen),
    Rows(&'a dyn RowList),
    Keyed(&'a dyn KeyedRows),
    Nested(&'a dyn Visit),
    /// A [`FieldKind::Toggle`]'s fields when on.
    Toggle(Option<&'a dyn Visit>),
    /// One action (the macro's `root`).
    Action(&'a Action),
    Actions(&'a [Action]),
}

/// One field's value, mutably borrowed: [`FieldRef`]'s variants, each
/// holding its value mutably.
#[derive(Debug)]
pub enum FieldMut<'a> {
    Text(&'a mut String),
    /// Edits keep the name's key in step, as for every name below.
    Name(NameMut<'a>),
    Ref(NameMut<'a>, EntityKind),
    Output(NameMut<'a>, BindingRole),
    Bool(&'a mut bool),
    OptionalBool(&'a mut Option<bool>),
    Number(NumberMut<'a>),
    Bounded(NumberMut<'a>, Bounded),
    Positive(&'a mut NonZeroU32),
    Monitor(&'a mut MonitorSlot),
    OptionalPositive(&'a mut Option<NonZeroU32>),
    Value(&'a mut ScalarValue),
    NumberExpr(&'a mut ScalarValue),
    Point(&'a mut CoordRef<kind::Point>),
    Area(&'a mut CoordRef<kind::SearchArea>),
    Path(&'a mut CoordRef<kind::MousePath>),
    Color(&'a mut ColorSource),
    Count(&'a mut Option<Count>),
    ItemRefs(&'a mut Vec<ItemRef>),
    Tags(&'a mut Vec<TagName>),
    TagFilters(&'a mut Vec<TagFilter>),
    Enum(&'a mut dyn WireEnum),
    Key(&'a mut Key),
    OptionalKey(&'a mut Option<Key>),
    Keys(&'a mut Vec<Key>),
    FixedColor(&'a mut Option<Rgb>),
    HexColor(&'a mut String),
    OneOf(&'a mut dyn Chosen),
    Rows(&'a mut dyn RowList),
    Keyed(&'a mut dyn KeyedRows),
    Nested(&'a mut dyn Visit),
    Toggle(&'a mut dyn Toggled),
    Action(&'a mut Action),
    Actions(&'a mut Vec<Action>),
}

/// A number field's value, by how it is held.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum NumberRef {
    Int(i32),
    Float(f64),
    Byte(u8),
    /// A whole number from 1.
    Positive(u32),
    OptionalPositive(Option<u32>),
    OptionalFloat(Option<f64>),
}

impl NumberRef {
    /// The number; `None` when unset.
    pub fn get(self) -> Option<f64> {
        match self {
            Self::Int(n) => Some(f64::from(n)),
            Self::Float(n) | Self::OptionalFloat(Some(n)) => Some(n),
            Self::Byte(n) => Some(f64::from(n)),
            Self::Positive(n) | Self::OptionalPositive(Some(n)) => Some(f64::from(n)),
            Self::OptionalPositive(None) | Self::OptionalFloat(None) => None,
        }
    }
}

/// [`NumberRef`]'s shapes, held mutably.
#[derive(Debug)]
pub enum NumberMut<'a> {
    Int(&'a mut i32),
    Float(&'a mut f64),
    Byte(&'a mut u8),
    Positive(&'a mut NonZeroU32),
    OptionalPositive(&'a mut Option<NonZeroU32>),
    OptionalFloat(&'a mut Option<f64>),
}

impl NumberMut<'_> {
    /// The number; `None` when unset.
    pub fn get(&self) -> Option<f64> {
        match self {
            Self::Int(n) => n.number_ref(),
            Self::Float(n) => n.number_ref(),
            Self::Byte(n) => n.number_ref(),
            Self::Positive(n) => NumberRef::Positive(n.get()),
            Self::OptionalPositive(n) => n.number_ref(),
            Self::OptionalFloat(n) => n.number_ref(),
        }
        .get()
    }
}

/// A type a `kind = Bounded(..)` field may have: a number.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a number, so it cannot be `kind = Bounded(..)`"
)]
pub trait AsNumber {
    /// The unit the number shows with.
    const UNIT: Option<&'static str> = None;
    fn number_ref(&self) -> NumberRef;
    fn number_mut(&mut self) -> NumberMut<'_>;
}

/// A type a `kind = NumberExpr` or `kind = Value` field may have.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a ScalarValue, so it cannot be `kind = NumberExpr` or `kind = Value`"
)]
pub trait AsScalar {
    /// The unit the value shows with.
    const UNIT: Option<&'static str> = None;
    fn scalar_ref(&self) -> &ScalarValue;
    fn scalar_mut(&mut self) -> &mut ScalarValue;
}

/// A type a `kind = Ref(..)` or `output = ..` field may have: a name.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a name, so it cannot be `kind = Ref(..)` or `output = ..`"
)]
pub trait AsName {
    fn name_ref(&self) -> &str;
    fn name_mut(&mut self) -> NameMut<'_>;
}

/// A type a `kind = Text` field may have: text, or a name that is no
/// reference.
#[diagnostic::on_unimplemented(message = "`{Self}` is not text, so it cannot be `kind = Text`")]
pub trait AsText {
    fn text_ref(&self) -> FieldRef<'_>;
    fn text_mut(&mut self) -> FieldMut<'_>;
}

macro_rules! as_number {
    ($($T:ty => $Shape:ident($r:pat => $read:expr);)+) => {
        $(impl AsNumber for $T {
            fn number_ref(&self) -> NumberRef {
                let $r = self;
                NumberRef::$Shape($read)
            }
            fn number_mut(&mut self) -> NumberMut<'_> {
                NumberMut::$Shape(self)
            }
        })+
    };
}

as_number! {
    i32 => Int(v => *v);
    f64 => Float(v => *v);
    u8 => Byte(v => *v);
    NonZeroU32 => Positive(v => v.get());
    Option<NonZeroU32> => OptionalPositive(v => v.map(NonZeroU32::get));
    Option<f64> => OptionalFloat(v => *v);
}

impl AsScalar for ScalarValue {
    fn scalar_ref(&self) -> &ScalarValue {
        self
    }
    fn scalar_mut(&mut self) -> &mut ScalarValue {
        self
    }
}

impl<K: Kind> AsName for EntityName<K> {
    fn name_ref(&self) -> &str {
        self.as_str()
    }
    fn name_mut(&mut self) -> NameMut<'_> {
        self.as_mut()
    }
}

impl AsText for String {
    fn text_ref(&self) -> FieldRef<'_> {
        FieldRef::Text(self)
    }
    fn text_mut(&mut self) -> FieldMut<'_> {
        FieldMut::Text(self)
    }
}

impl<K: Kind> AsText for EntityName<K> {
    fn text_ref(&self) -> FieldRef<'_> {
        FieldRef::Name(self.as_str())
    }
    fn text_mut(&mut self) -> FieldMut<'_> {
        FieldMut::Name(self.as_mut())
    }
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

/// String enums that are field values.
macro_rules! enum_field_values {
    ($($T:ty),+ $(,)?) => {
        $(
            impl FieldType for $T {
                const KIND: FieldKind = FieldKind::Enum(<$T>::CHOICES);
                fn field_ref(&self) -> FieldRef<'_> {
                    FieldRef::Enum(self)
                }
                fn field_mut(&mut self) -> FieldMut<'_> {
                    FieldMut::Enum(self)
                }
            }

            impl WireEnum for $T {
                fn wire(&self) -> &'static str {
                    self.as_str()
                }
                fn label(&self) -> &'static str {
                    <$T>::label(*self)
                }
                fn choices(&self) -> &'static [Choice] {
                    <$T>::CHOICES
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
        )+
    };
}

enum_field_values!(
    crate::CatalogItemSort,
    crate::HotkeyTrigger,
    crate::ListSort,
    crate::MaskShape,
    crate::OwnSort,
    VariableType,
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
    const PLACEHOLDER: FieldSpec = FieldSpec {
        key: "",
        label: "",
        help: "",
        kind: FieldKind::Text,
        required: false,
        needed: false,
        show: Show::Never,
        side: FormSide::Basic,
        section: "",
        unit: None,
    };
    let mut out = [PLACEHOLDER; N];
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

/// [`ActionType::fields`] and [`ActionKind`]'s [`Visit`]: each variant's
/// struct, which derives them.
macro_rules! action_fields {
    ($($Variant:ident($T:ty)),+ $(,)?) => {
        impl ActionType {
            /// The fields this type's actions have, in wire order.
            pub const fn fields(self) -> &'static [FieldSpec] {
                match self {
                    $(Self::$Variant => <$T as Fields>::FIELDS,)+
                }
            }
        }

        /// An action's fields are its struct's, in wire order. Nested
        /// actions and rows are one value each; follow them yourself. A
        /// field it ignores is one its mode does not use: the executor never
        /// reads it, the editor hides it, and validate skips it.
        impl Visit for ActionKind {
            fn visit<'a>(&'a self, visitor: &mut dyn FnMut(&'static FieldSpec, FieldRef<'a>)) {
                match self {
                    $(ActionKind::$Variant(data) => <$T as Visit>::visit(data, visitor),)+
                }
            }

            fn visit_mut<'a>(
                &'a mut self,
                visitor: &mut dyn FnMut(&'static FieldSpec, FieldMut<'a>),
            ) {
                match self {
                    $(ActionKind::$Variant(data) => <$T as Visit>::visit_mut(data, visitor),)+
                }
            }

            fn ignores(&self, field: &FieldSpec) -> bool {
                match self {
                    $(ActionKind::$Variant(data) => <$T as Visit>::ignores(data, field),)+
                }
            }

            /// Where `new` has none, a new action is a blank one, not its
            /// struct's `Default`: that is what a file without the field
            /// reads as.
            fn changed(&self, field: &FieldSpec, new: &NewValues) -> bool {
                match self {
                    $(ActionKind::$Variant(data) => {
                        static BLANK: LazyLock<ActionKind> =
                            LazyLock::new(|| ActionKind::blank(ActionType::$Variant));
                        let new = new.action(ActionType::$Variant).unwrap_or(&BLANK);
                        let ActionKind::$Variant(new) = new else {
                            unreachable!("a new action is of the type asked for")
                        };
                        <$T as Differs>::differs(data, new, field)
                    })+
                }
            }
        }
    };
}

/// The wire keys of a branch's actions and of its Else actions.
pub const SUBACTIONS: &str = "subactions";
pub const ELSE_ACTIONS: &str = "elseactions";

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
        self.has_field(SUBACTIONS)
    }

    /// This type's actions can hold an Else branch.
    pub const fn has_else(self) -> bool {
        self.has_field(ELSE_ACTIONS)
    }
}

action_fields! {
    Loop(Loop),
    Conditional(Conditional),
    ImageSearch(ImageSearch),
    Ocr(Ocr),
    FindPixel(FindPixel),
    ForEachRow(ForEachRow),
    ForEachCell(ForEachCell),
    Wait(Wait),
    Prompt(Prompt),
    Move(Move),
    FollowPath(FollowPath),
    Press(Press),
    Scroll(Scroll),
    Type(Type),
    SetVariable(SetVariable),
    SaveVariable(SaveVariable),
    FocusWindow(FocusWindow),
    RunMacro(RunMacro),
    NavigateKey(NavigateKey),
    LoopJump(LoopJump),
    NavigateSelect(NavigateSelect),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::PressInput;

    /// Every field saved anywhere: the macro's, every action's, the
    /// program's and the run options', nested ones included.
    fn every_field() -> Vec<&'static FieldSpec> {
        fn walk(fields: &'static [FieldSpec], out: &mut Vec<&'static FieldSpec>) {
            for f in fields {
                out.push(f);
                if let Some(inner) = f.kind.inner() {
                    walk(inner, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(<crate::Macro as Fields>::FIELDS, &mut out);
        walk(<crate::ActionFlags as Fields>::FIELDS, &mut out);
        walk(<crate::Program as Fields>::FIELDS, &mut out);
        walk(<crate::RunOptions as Fields>::FIELDS, &mut out);
        for t in ActionType::ALL {
            walk(t.fields(), &mut out);
        }
        out
    }

    /// Every bounded number is advertised with its range somewhere.
    #[test]
    fn every_bounded_field_has_a_field() {
        let fields = every_field();
        for b in Bounded::ALL {
            let used = fields.iter().any(|f| f.kind == FieldKind::Bounded(*b));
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
            kind.visit(&mut |f, _| seen.push(f.key));
            assert_eq!(seen, spec, "{t:?} visit");
            let mut seen = Vec::new();
            kind.visit_mut(&mut |f, _| seen.push(f.key));
            assert_eq!(seen, spec, "{t:?} visit_mut");
        }
    }

    #[test]
    fn visit_mut_sets_through_the_field() {
        let mut kind = ActionKind::blank(ActionType::Press);
        kind.visit_mut(&mut |f, v| match (f.key, v) {
            ("state", FieldMut::Enum(e)) => {
                assert!(!e.set_wire("nope"));
                assert!(e.set_wire("up"));
            }
            ("input", FieldMut::OneOf(input)) => match input.chosen_mut() {
                (alt, FieldMut::Enum(button)) if alt.key == "button" => {
                    assert!(button.set_wire("right"))
                }
                (alt, _) => panic!("a blank press holds a button, not a {}", alt.key),
            },
            _ => {}
        });
        let mut state = None;
        kind.visit(&mut |f, v| {
            if let ("state", FieldRef::Enum(s)) = (f.key, v) {
                state = Some(s.wire());
            }
        });
        assert_eq!(state, Some(PressState::Up.as_str()));
        assert_eq!(
            kind,
            ActionKind::Press(Press::new(
                PressInput::Button(MouseButton::Right),
                PressState::Up
            ))
        );
    }

    /// A new action's advanced fields count as unchanged, and each counts
    /// once it holds something else.
    #[test]
    fn an_advanced_field_is_changed_when_a_blank_has_it_otherwise() {
        for &t in ActionType::ALL {
            let blank = ActionKind::blank(t);
            for field in t.fields() {
                assert!(
                    !blank.changed(field, NewValues::built_in()),
                    "{t:?} {}",
                    field.key
                );
            }
        }
        let mut kind = ActionKind::blank(ActionType::NavigateSelect);
        kind.visit_mut(&mut |f, v| match (f.key, v) {
            ("inrow", FieldMut::Name(mut name)) => name.set(""),
            ("wrapedges", FieldMut::Bool(on)) => *on = false,
            ("program", FieldMut::Ref(mut name, _)) => name.set("Game"),
            _ => {}
        });
        let changed: Vec<_> = ActionType::NavigateSelect
            .fields()
            .iter()
            .filter(|field| kind.changed(field, NewValues::built_in()))
            .map(|field| field.key)
            .collect();
        assert_eq!(changed, ["wrapedges", "inrow"], "program is not advanced");

        // Against a new one that starts like it, a blank one is changed.
        let mut new = NewValues::default();
        new.set_action(kind.clone());
        let blank = ActionKind::blank(ActionType::NavigateSelect);
        for field in ActionType::NavigateSelect.fields() {
            assert!(!kind.changed(field, &new), "{}", field.key);
            let differs = changed.contains(&field.key);
            assert_eq!(blank.changed(field, &new), differs, "{}", field.key);
        }
    }

    #[test]
    fn keys_are_unique_within_a_type() {
        for &t in ActionType::ALL {
            let mut keys: Vec<_> = t.fields().iter().flat_map(FieldSpec::wire_keys).collect();
            keys.extend(
                <crate::ActionFlags as Fields>::FIELDS
                    .iter()
                    .flat_map(FieldSpec::wire_keys),
            );
            let n = keys.len();
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), n, "{t:?} repeats a key");
        }
    }
}
