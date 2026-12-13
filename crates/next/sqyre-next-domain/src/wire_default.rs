//! One default per field (I20): what `Default` builds, what serde fills in
//! for an omitted key, and what serde leaves out on write are one value.
//!
//! A field whose default is its type's own `Default` uses
//! `#[serde(default, skip_serializing_if = "sqyre_next_domain::is_default")]`.
//! Any other default is named once with [`wire_default!`], which makes a
//! type with `value()` and `is(..)`, both used by the field:
//!
//! ```ignore
//! wire_default!(pub(crate) OcrBlur: i32 = 1);
//! #[serde(default = "OcrBlur::value", skip_serializing_if = "OcrBlur::is")]
//! pub blur: i32,
//! ```
//!
//! and the holding type's `Default` reads `OcrBlur::value()`. An emptied
//! value is not its default, so it is written (`''`) and read back as is.

/// Whether `v` is its type's `Default`: the skip predicate of a field whose
/// default that is. A name field skips with its type's `is_empty`, which
/// reads the spelling: a name's `==` compares keys, so a whitespace-only
/// name would equal the empty default and be lost.
pub fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

/// Equality as written: what a [`wire_default!`] skip predicate compares, so
/// a value is left out only when writing it would write the default. Plain
/// values compare with `==`; names compare their spelling, since their `==`
/// compares keys ("OCRTEXT" is not the default "ocrText" on the wire).
pub trait SameAsWritten {
    fn same_as_written(&self, other: &Self) -> bool;
}

macro_rules! same_as_written_by_eq {
    ($($T:ty),+) => {$(
        impl SameAsWritten for $T {
            fn same_as_written(&self, other: &Self) -> bool {
                self == other
            }
        }
    )+};
}

same_as_written_by_eq!(
    Option<crate::Count>,
    bool,
    u8,
    i32,
    std::num::NonZeroU32,
    f64,
    String,
    crate::ScalarValue,
    crate::ColorSource
);

impl<K: crate::Kind> SameAsWritten for crate::EntityName<K> {
    fn same_as_written(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

/// Name a field default other than its type's own; see the module docs.
#[macro_export]
macro_rules! wire_default {
    ($(#[$doc:meta])* $vis:vis $name:ident: $ty:ty = $value:expr) => {
        $(#[$doc])*
        $vis struct $name;

        impl $name {
            /// The default.
            $vis fn value() -> $ty {
                $value
            }

            /// Whether `v` is the default as written, so serde leaves it out.
            $vis fn is(v: &$ty) -> bool {
                $crate::SameAsWritten::same_as_written(v, &Self::value())
            }
        }
    };
}
