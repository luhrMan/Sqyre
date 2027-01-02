//! Names and the one way to compare them.
//!
//! [`NameKey::of`] is the only name comparison. Entity names, variable names
//! and tags hold their spelling privately and compare, hash and order by
//! their key, so two spellings with one key are one name. The spelling is
//! kept verbatim: it is what the wire format holds and what the UI shows.

use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;

use crate::kind_ops::OpKind;

use crate::text_serde::text_serde;
use caseless::Caseless;
use unicode_normalization::UnicodeNormalization;

use crate::{EntityKind, ProgramEntityKind};

/// `text` with what [`NameKey`] takes for one spelling written one way: for
/// finding names inside a longer text. Two names compare by their key.
pub fn case_folded(text: &str) -> String {
    text.chars().nfd().default_case_fold().nfd().collect()
}

/// The comparison key of a name: the name trimmed, then compared by Unicode
/// canonical caseless matching (default case folding over NFD, with no
/// locale tailoring). "Farm", " farm " and "FARM" share a key; so do "ß" and
/// "ss", and a composed and a decomposed "é". Turkish "İ" folds to "i̇", not
/// "i".
///
/// A key is built once, when its name is, and never per comparison.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NameKey(Box<str>);

impl NameKey {
    /// The key of `name`.
    pub fn of(name: &str) -> Self {
        Self(case_folded(name.trim()).into())
    }

    /// Whether the name was empty or only whitespace.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for NameKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("NameKey").field(&self.0).finish()
    }
}

mod sealed {
    pub trait Sealed {}
}

/// A kind of named entity: the `K` of [`EntityName<K>`]. One marker type per
/// [`EntityKind`]; sealed, so the kinds are the ones in [`kind`].
pub trait Kind: sealed::Sealed + 'static {
    /// The kind this marker stands for.
    const KIND: EntityKind;
    /// The changes the kind allows, as [`EntityKind::ops`] gives them.
    const OPS: &'static [OpKind];
}

/// The marker types of the entity kinds.
///
/// Each row of `kinds!` is one kind: its marker, its [`EntityKind`] and the
/// changes it allows, `referable` when a field may name its entities. A
/// row gives the marker its capability traits
/// ([`Creatable`](crate::Creatable), [`Renamable`](crate::Renamable), …) and [`EntityKind::ops`] its list, so
/// what the type system allows and what a menu offers are one fact.
pub mod kind {
    use super::{sealed, EntityKind, Kind, OpKind, ProgramEntityKind};
    use crate::kind_ops::{Creatable, Deletable, Duplicable, Movable, Referable, Renamable};

    macro_rules! allows {
        (New, $Marker:ident) => {
            impl Creatable for $Marker {}
        };
        (Duplicate, $Marker:ident) => {
            impl Duplicable for $Marker {}
        };
        (Rename, $Marker:ident) => {
            impl Renamable for $Marker {}
        };
        (Delete, $Marker:ident) => {
            impl Deletable for $Marker {}
        };
        (Move, $Marker:ident) => {
            impl Movable for $Marker {}
        };
    }

    macro_rules! referable {
        (referable, $Marker:ident) => {
            impl Referable for $Marker {}
        };
    }

    macro_rules! kinds {
        ($($(#[$doc:meta])* $Marker:ident = ($($kind:tt)+) $($flag:ident)?: $($op:ident),+;)+) => {
            $(
                $(#[$doc])*
                #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
                pub enum $Marker {}

                impl sealed::Sealed for $Marker {}

                impl Kind for $Marker {
                    const KIND: EntityKind = $($kind)+;
                    const OPS: &'static [OpKind] = &[$(OpKind::$op),+];
                }

                $(allows!($op, $Marker);)+
                $(referable!($flag, $Marker);)?
            )+

            impl EntityKind {
                /// The changes an entity of this kind may take, in menu
                /// order. Per-entity refusals (a fixed name, the root loop)
                /// are the library's to make.
                pub const fn ops(self) -> &'static [OpKind] {
                    match self {
                        $($($kind)+ => <$Marker as Kind>::OPS,)+
                    }
                }
            }
        };
    }

    kinds! {
        /// A macro.
        Macro = (EntityKind::Macro) referable: New, Duplicate, Rename, Delete;
        /// An action of a macro. Its name is a field, so a new name is an
        /// edit, not a rename.
        Action = (EntityKind::Action) referable: New, Duplicate, Delete, Move;
        /// A variable of a macro.
        Variable = (EntityKind::Variable): New, Rename, Delete;
        /// A program.
        Program = (EntityKind::Program) referable: New, Duplicate, Rename, Delete;
        /// An item of a program.
        Item = (EntityKind::Of(ProgramEntityKind::Item)) referable: New, Duplicate, Rename, Delete;
        /// A point of a program.
        Point = (EntityKind::Of(ProgramEntityKind::Point)) referable: New, Duplicate, Rename, Delete;
        /// A search area of a program.
        SearchArea = (EntityKind::Of(ProgramEntityKind::SearchArea)) referable: New, Duplicate, Rename, Delete;
        /// A mouse path of a program.
        MousePath = (EntityKind::Of(ProgramEntityKind::MousePath)) referable: New, Duplicate, Rename, Delete;
        /// A mask of a program.
        Mask = (EntityKind::Of(ProgramEntityKind::Mask)) referable: New, Duplicate, Rename, Delete;
        /// An atlas of a program.
        Atlas = (EntityKind::Of(ProgramEntityKind::Atlas)) referable: New, Duplicate, Rename, Delete;
        /// An overlay button of a program. Its name is its macro's, so it
        /// is renamed only with its macro, and a program holds one per
        /// macro, so it is not duplicated.
        OverlayButton = (EntityKind::Of(ProgramEntityKind::OverlayButton)) referable: New, Delete;
        /// One image of an item.
        Variant = (EntityKind::Variant) referable: New, Duplicate, Rename, Delete;
    }
}

/// A spelling and its key, kept in step.
#[derive(Clone)]
struct Spelled {
    spelling: String,
    key: NameKey,
}

impl Spelled {
    fn new(spelling: String) -> Self {
        let key = NameKey::of(&spelling);
        Self { spelling, key }
    }

    fn edit<R>(&mut self, f: impl FnOnce(&mut String) -> R) -> R {
        let out = f(&mut self.spelling);
        self.key = NameKey::of(&self.spelling);
        out
    }
}

impl Default for Spelled {
    fn default() -> Self {
        Self::new(String::new())
    }
}

/// A mutable borrow of a name's spelling that keeps its key in step: what
/// the field tables hand out for a name field.
pub struct NameMut<'a> {
    spelled: &'a mut Spelled,
}

impl NameMut<'_> {
    /// The spelling, as written.
    pub fn as_str(&self) -> &str {
        &self.spelled.spelling
    }

    /// The comparison key.
    pub fn key(&self) -> &NameKey {
        &self.spelled.key
    }

    /// Edits the spelling in place; the key follows.
    pub fn edit<R>(&mut self, f: impl FnOnce(&mut String) -> R) -> R {
        self.spelled.edit(f)
    }

    /// Replaces the spelling.
    pub fn set(&mut self, spelling: impl Into<String>) {
        *self.spelled = Spelled::new(spelling.into());
    }
}

impl fmt::Debug for NameMut<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "NameMut({:?})", self.as_str())
    }
}

/// Implements the shared surface of a spelled name: construction, access,
/// key-based `Eq` / `Ord` / `Hash`, verbatim `Display` and serde.
macro_rules! spelled_name {
    ($Name:ident $(<$K:ident: $Bound:path>)?) => {
        impl$(<$K: $Bound>)? $Name$(<$K>)? {
            /// A name spelled `spelling`, kept verbatim. Never fails: a bad
            /// name is reported by validation, not refused here.
            pub fn new(spelling: impl Into<String>) -> Self {
                let spelled = Spelled::new(spelling.into());
                Self::from_spelled(spelled)
            }

            /// The spelling, as written.
            pub fn as_str(&self) -> &str {
                &self.spelled.spelling
            }

            /// The comparison key.
            pub fn key(&self) -> &NameKey {
                &self.spelled.key
            }

            /// Whether the spelling is the empty string. A whitespace-only
            /// name is not empty (it is blank: `key().is_empty()`), so it
            /// saves as written.
            pub fn is_empty(&self) -> bool {
                self.spelled.spelling.is_empty()
            }

            /// Edits the spelling in place; the key follows.
            pub fn edit<R>(&mut self, f: impl FnOnce(&mut String) -> R) -> R {
                self.spelled.edit(f)
            }

            /// An edit handle that keeps the key in step.
            pub fn as_mut(&mut self) -> NameMut<'_> {
                NameMut {
                    spelled: &mut self.spelled,
                }
            }
        }

        impl$(<$K: $Bound>)? From<&str> for $Name$(<$K>)? {
            fn from(spelling: &str) -> Self {
                Self::new(spelling)
            }
        }

        impl$(<$K: $Bound>)? From<String> for $Name$(<$K>)? {
            fn from(spelling: String) -> Self {
                Self::new(spelling)
            }
        }

        impl$(<$K: $Bound>)? Clone for $Name$(<$K>)? {
            fn clone(&self) -> Self {
                Self::from_spelled(self.spelled.clone())
            }
        }

        impl$(<$K: $Bound>)? Default for $Name$(<$K>)? {
            fn default() -> Self {
                Self::from_spelled(Spelled::default())
            }
        }

        impl$(<$K: $Bound>)? PartialEq for $Name$(<$K>)? {
            fn eq(&self, other: &Self) -> bool {
                self.key() == other.key()
            }
        }

        impl$(<$K: $Bound>)? Eq for $Name$(<$K>)? {}

        impl$(<$K: $Bound>)? PartialOrd for $Name$(<$K>)? {
            fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
                Some(self.cmp(other))
            }
        }

        impl$(<$K: $Bound>)? Ord for $Name$(<$K>)? {
            fn cmp(&self, other: &Self) -> Ordering {
                self.key().cmp(other.key())
            }
        }

        impl$(<$K: $Bound>)? Hash for $Name$(<$K>)? {
            fn hash<H: Hasher>(&self, state: &mut H) {
                self.key().hash(state);
            }
        }

        impl$(<$K: $Bound>)? fmt::Display for $Name$(<$K>)? {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl$(<$K: $Bound>)? fmt::Debug for $Name$(<$K>)? {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}({:?})", stringify!($Name), self.as_str())
            }
        }

        text_serde!($Name$(<$K: $Bound>)?, as_str, Self::new);
    };
}

/// The name of one entity of kind `K`. Two names of one kind are equal when
/// their keys are, so `a.name == b.name` is the one-name-key comparison.
pub struct EntityName<K: Kind> {
    spelled: Spelled,
    kind: PhantomData<fn() -> K>,
}

spelled_name!(EntityName<K: Kind>);

impl<K: Kind> EntityName<K> {
    fn from_spelled(spelled: Spelled) -> Self {
        Self {
            spelled,
            kind: PhantomData,
        }
    }

    /// The kind this name belongs to.
    pub const KIND: EntityKind = K::KIND;
}

/// The key of a tag path: one [`NameKey`] per non-empty `/` segment.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Default)]
pub struct TagKey(Box<[NameKey]>);

impl From<NameKey> for TagKey {
    /// The key of the outermost tag of that name.
    fn from(segment: NameKey) -> Self {
        Self(Box::new([segment]))
    }
}

impl TagKey {
    /// The keys of the segments, outermost first.
    pub fn segments(&self) -> &[NameKey] {
        &self.0
    }

    /// Whether the tag has no non-empty segment.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether `self` is `other` or one of its descendants ("Farm/Wheat"
    /// is under "farm").
    pub fn is_under(&self, other: &TagKey) -> bool {
        self.0.starts_with(&other.0)
    }
}

/// A tag path such as "Farm/Wheat": segments split on `/` and trimmed, each
/// keyed as a name, empty segments dropped. "Farm / wheat" and "farm/Wheat"
/// are one tag. The spelling is kept as written.
#[derive(Clone, Default)]
pub struct TagName {
    spelling: String,
    key: TagKey,
}

impl TagName {
    /// A tag spelled `spelling`, kept verbatim.
    pub fn new(spelling: impl Into<String>) -> Self {
        let spelling = spelling.into();
        let key = Self::key_of(&spelling);
        Self { spelling, key }
    }

    fn key_of(spelling: &str) -> TagKey {
        TagKey(
            spelling
                .split('/')
                .map(NameKey::of)
                .filter(|key| !key.is_empty())
                .collect(),
        )
    }

    /// The spelling, as written.
    pub fn as_str(&self) -> &str {
        &self.spelling
    }

    /// The comparison key.
    pub fn key(&self) -> &TagKey {
        &self.key
    }

    /// Whether the spelling is the empty string. A tag of only slashes and
    /// whitespace is not empty (it is blank: `key().is_empty()`).
    pub fn is_empty(&self) -> bool {
        self.spelling.is_empty()
    }

    /// The non-empty segments, trimmed, as written.
    pub fn segments(&self) -> impl Iterator<Item = &str> {
        self.spelling
            .split('/')
            .map(str::trim)
            .filter(|segment| !segment.is_empty())
    }

    /// Edits the spelling in place; the key follows.
    pub fn edit<R>(&mut self, f: impl FnOnce(&mut String) -> R) -> R {
        let out = f(&mut self.spelling);
        self.key = Self::key_of(&self.spelling);
        out
    }

    /// The tag in the same place whose last segment is `name`, which may
    /// hold more segments; `None` when `name` has none.
    pub fn with_last(&self, name: &str) -> Option<Self> {
        let named = Self::new(name);
        if named.key().is_empty() {
            return None;
        }
        let mut segments: Vec<&str> = self.segments().collect();
        segments.pop();
        segments.extend(named.segments());
        Some(Self::new(segments.join("/")))
    }

    /// This tag once the one with the key `from` is called `to`; `None` when
    /// it is not under that.
    pub(crate) fn moved(&self, from: &TagKey, to: &str) -> Option<Self> {
        if !self.key.is_under(from) {
            return None;
        }
        let rest = self.segments().skip(from.segments().len());
        let segments: Vec<&str> = std::iter::once(to).chain(rest).collect();
        Some(Self::new(segments.join("/")))
    }
}

/// The spelling a group of one segment shows when two tags spell it
/// differently: the one that sorts first by code point ("Farm" before
/// "farm"), so the choice does not depend on load or save order.
pub fn shared_spelling<'a>(one: &'a str, other: &'a str) -> &'a str {
    one.min(other)
}

impl PartialEq for TagName {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl Eq for TagName {}

impl PartialOrd for TagName {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for TagName {
    fn cmp(&self, other: &Self) -> Ordering {
        self.key.cmp(&other.key)
    }
}

impl Hash for TagName {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key.hash(state);
    }
}

impl fmt::Display for TagName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.spelling)
    }
}

impl fmt::Debug for TagName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TagName({:?})", self.spelling)
    }
}

text_serde!(TagName, as_str, Self::new);

/// An Image Search tag filter as stored: `+tag` includes, `-tag` excludes,
/// a bare tag includes. The spelling is kept as written; two filters are
/// equal when their polarity and tag key are.
#[derive(Clone, Default)]
pub struct TagFilter {
    spelling: String,
    include: bool,
    tag: TagName,
}

impl TagFilter {
    /// The filter spelled `spelling`, kept verbatim.
    pub fn new(spelling: impl Into<String>) -> Self {
        let spelling = spelling.into();
        let t = spelling.trim();
        let (include, rest) = match (t.strip_prefix('+'), t.strip_prefix('-')) {
            (Some(rest), _) => (true, rest),
            (None, Some(rest)) => (false, rest),
            (None, None) => (true, t),
        };
        let tag = TagName::new(rest.trim());
        Self {
            spelling,
            include,
            tag,
        }
    }

    /// The filter that includes (`+tag`) or excludes (`-tag`) `tag`.
    pub fn of(include: bool, tag: &TagName) -> Self {
        let sign = if include { '+' } else { '-' };
        Self::new(format!("{sign}{}", tag.as_str().trim()))
    }

    /// The spelling, as written.
    pub fn as_str(&self) -> &str {
        &self.spelling
    }

    /// Whether the filter includes its tag (`+` or bare) rather than
    /// excluding it (`-`).
    pub fn is_include(&self) -> bool {
        self.include
    }

    /// The tag filtered on.
    pub fn tag(&self) -> &TagName {
        &self.tag
    }

    /// Whether the filter names no tag (blank, or a lone `+` / `-`): it
    /// filters nothing.
    pub fn is_blank(&self) -> bool {
        self.tag.key().is_empty()
    }
}

impl PartialEq for TagFilter {
    fn eq(&self, other: &Self) -> bool {
        self.include == other.include && self.tag == other.tag
    }
}

impl Eq for TagFilter {}

impl Hash for TagFilter {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.include.hash(state);
        self.tag.hash(state);
    }
}

impl fmt::Display for TagFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.spelling)
    }
}

impl fmt::Debug for TagFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TagFilter({:?})", self.spelling)
    }
}

text_serde!(TagFilter, as_str, Self::new);

impl From<&str> for TagName {
    fn from(spelling: &str) -> Self {
        Self::new(spelling)
    }
}

impl From<String> for TagName {
    fn from(spelling: String) -> Self {
        Self::new(spelling)
    }
}

impl From<&str> for TagFilter {
    fn from(spelling: &str) -> Self {
        Self::new(spelling)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One row of the key table: two spellings and whether they are one name.
    struct Row {
        name: &'static str,
        a: &'static str,
        b: &'static str,
        same: bool,
    }

    const ROWS: &[Row] = &[
        Row {
            name: "ascii_case",
            a: "Farm",
            b: "fARM",
            same: true,
        },
        Row {
            name: "ascii_differs",
            a: "Farm",
            b: "Form",
            same: false,
        },
        Row {
            name: "sharp_s_folds_to_ss",
            a: "Straße",
            b: "STRASSE",
            same: true,
        },
        Row {
            name: "composed_e_matches_decomposed",
            a: "caf\u{e9}",
            b: "cafe\u{301}",
            same: true,
        },
        Row {
            name: "composed_e_matches_upper_decomposed",
            a: "CAF\u{c9}",
            b: "cafe\u{301}",
            same: true,
        },
        Row {
            name: "turkish_dotted_i_is_not_i",
            a: "\u{130}stanbul",
            b: "istanbul",
            same: false,
        },
        Row {
            name: "turkish_dotted_i_matches_i_dot",
            a: "\u{130}stanbul",
            b: "i\u{307}stanbul",
            same: true,
        },
        Row {
            name: "dotless_i_is_not_i",
            a: "\u{131}",
            b: "i",
            same: false,
        },
        Row {
            name: "outer_whitespace_trimmed",
            a: "  Farm\t",
            b: "farm",
            same: true,
        },
        Row {
            name: "inner_whitespace_kept",
            a: "my farm",
            b: "myfarm",
            same: false,
        },
        Row {
            name: "case_only_rename",
            a: "Old Name",
            b: "old name",
            same: true,
        },
    ];

    #[test]
    fn name_key_table() {
        for row in ROWS {
            assert_eq!(
                NameKey::of(row.a) == NameKey::of(row.b),
                row.same,
                "row {}: {:?} vs {:?}",
                row.name,
                row.a,
                row.b
            );
        }
    }

    #[test]
    fn whitespace_only_key_is_empty() {
        assert!(NameKey::of(" \t ").is_empty());
        assert!(!NameKey::of(" a ").is_empty());
    }

    #[test]
    fn entity_name_equality_is_by_key_and_spelling_is_verbatim() {
        let a = EntityName::<kind::Macro>::new(" Farm ");
        let b = EntityName::<kind::Macro>::new("farm");
        assert_eq!(a, b);
        assert_eq!(a.as_str(), " Farm ");
        assert_eq!(a.to_string(), " Farm ");
        assert_eq!(
            EntityName::<kind::Item>::KIND,
            EntityKind::Of(ProgramEntityKind::Item)
        );
    }

    #[test]
    fn edit_keeps_the_key_in_step() {
        let mut name = EntityName::<kind::Macro>::new("Farm");
        name.edit(|s| s.push_str(" Two"));
        assert_eq!(name, EntityName::new("FARM two"));
        let mut var = EntityName::<kind::Variable>::new("n");
        var.edit(|s| *s = "Count".into());
        assert_eq!(var.key(), &NameKey::of("count"));
    }

    #[test]
    fn name_mut_keeps_the_key_in_step() {
        let mut name = EntityName::<kind::Macro>::new("Farm");
        let mut edit = name.as_mut();
        assert_eq!(edit.as_str(), "Farm");
        edit.edit(|s| s.push('s'));
        assert_eq!(edit.key(), &NameKey::of("FARMS"));
        edit.set("Mine");
        assert_eq!(format!("{edit:?}"), "NameMut(\"Mine\")");
        assert_eq!(name, EntityName::new("mine"));
    }

    #[test]
    fn hash_and_order_follow_the_key() {
        use std::collections::HashSet;
        let names = ["b", "A", "a", "B"];
        let hashed: HashSet<EntityName<kind::Variable>> = names
            .iter()
            .map(|n| EntityName::<kind::Variable>::new(*n))
            .collect();
        assert_eq!(hashed.len(), 2);
        let mut sorted: Vec<EntityName<kind::Variable>> = names
            .iter()
            .map(|n| EntityName::<kind::Variable>::new(*n))
            .collect();
        sorted.sort();
        let sorted: Vec<&str> = sorted
            .iter()
            .map(EntityName::<kind::Variable>::as_str)
            .collect();
        // Sorted by key; a stable sort keeps one key's spellings in order.
        assert_eq!(sorted, ["A", "a", "b", "B"]);
    }

    #[test]
    fn serde_round_trips_the_spelling_verbatim() {
        let name = EntityName::<kind::Macro>::new("  Odd~Name ");
        let yaml = serde_yaml::to_string(&name).expect("encode");
        let back: EntityName<kind::Macro> = serde_yaml::from_str(&yaml).expect("decode");
        assert_eq!(back.as_str(), "  Odd~Name ");
        let tag = TagName::new("Farm / wheat");
        let yaml = serde_yaml::to_string(&tag).expect("encode");
        let back: TagName = serde_yaml::from_str(&yaml).expect("decode");
        assert_eq!(back.as_str(), "Farm / wheat");
    }

    #[test]
    fn tag_paths_key_segment_by_segment() {
        assert_eq!(TagName::new("Farm / wheat"), TagName::new("farm/Wheat"));
        assert_eq!(TagName::new("farm//wheat/"), TagName::new("Farm/Wheat"));
        assert_ne!(TagName::new("Farm/Wheat"), TagName::new("Farm Wheat"));
        assert!(TagName::new(" / ").key().is_empty());
        assert!(!TagName::new(" / ").is_empty());
        let farm = TagName::new("FARM");
        assert!(TagName::new("farm/wheat").key().is_under(farm.key()));
        assert!(!TagName::new("farmer").key().is_under(farm.key()));
        assert_eq!(
            TagName::new(" Farm / wheat ")
                .segments()
                .collect::<Vec<_>>(),
            ["Farm", "wheat"]
        );
    }

    #[test]
    fn defaults_clones_and_debug() {
        let name = EntityName::<kind::Program>::default();
        assert!(name.is_empty());
        assert!(!EntityName::<kind::Program>::new(" ").is_empty());
        assert!(EntityName::<kind::Program>::new(" ").key().is_empty());
        assert_eq!(name.clone(), name);
        assert_eq!(
            format!("{:?}", EntityName::<kind::Program>::new("P")),
            "EntityName(\"P\")"
        );
        assert_eq!(format!("{:?}", NameKey::of("N")), "NameKey(\"n\")");
        assert!(EntityName::<kind::Variable>::new("a") < EntityName::<kind::Variable>::new("B"));
        assert!(TagName::default().is_empty());
        assert_eq!(format!("{:?}", TagName::new("A/b")), "TagName(\"A/b\")");
        assert_eq!(TagName::new("A/b").to_string(), "A/b");
    }

    #[test]
    fn tag_edit_order_and_hash_follow_the_key() {
        use std::collections::HashSet;
        let mut tag = TagName::new("Farm");
        tag.edit(|s| s.push_str("/Wheat"));
        assert_eq!(tag.key().segments().len(), 2);
        assert_eq!(tag, TagName::new("farm / wheat"));
        assert!(TagName::new("a") < TagName::new("B"));
        assert!(TagName::new("a/z") > TagName::new("A"));
        let set: HashSet<TagName> = ["Farm", "farm", "FARM/x"].map(TagName::new).into();
        assert_eq!(set.len(), 2);
    }

    #[test]
    fn tag_filters_parse_polarity_and_compare_by_key() {
        let plus = TagFilter::new(" + Farm/wheat");
        assert!(plus.is_include());
        assert_eq!(plus.tag(), &TagName::new("farm / Wheat"));
        assert_eq!(plus.as_str(), " + Farm/wheat");
        assert_eq!(plus, TagFilter::new("farm/WHEAT"));
        assert_ne!(plus, TagFilter::new("-farm/wheat"));
        let minus = TagFilter::of(false, &TagName::new(" Raid "));
        assert_eq!(minus.to_string(), "-Raid");
        assert!(!minus.is_include());
        assert!(TagFilter::new(" - ").is_blank());
        assert!(TagFilter::default().is_blank());
        assert_eq!(format!("{minus:?}"), "TagFilter(\"-Raid\")");
        let set: std::collections::HashSet<TagFilter> =
            ["+a", "A", "-a"].map(TagFilter::from).into();
        assert_eq!(set.len(), 2);
        let yaml = serde_yaml::to_string(&plus).expect("encode");
        let back: TagFilter = serde_yaml::from_str(&yaml).expect("decode");
        assert_eq!(back.as_str(), " + Farm/wheat");
        assert_eq!(TagName::from(String::from("x")), TagName::from("X"));
    }

    #[test]
    fn shared_spelling_is_the_first_by_code_point() {
        assert_eq!(shared_spelling("farm", "Farm"), "Farm");
        assert_eq!(shared_spelling("Farm", "FARM"), "FARM");
        assert_eq!(shared_spelling("farm", "farm"), "farm");
    }
}
