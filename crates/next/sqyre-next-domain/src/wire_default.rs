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
/// default that is.
pub fn is_default<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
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

            /// Whether `v` is the default, so serde leaves it out.
            $vis fn is(v: &$ty) -> bool {
                *v == Self::value()
            }
        }
    };
}
