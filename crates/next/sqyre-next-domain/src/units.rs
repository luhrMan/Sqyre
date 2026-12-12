//! Numbers with a unit: what a `#[derive(Fields)]` field's unit comes from.
//! Each wraps its value, is written as the bare value, and is the value's
//! field everywhere else (its kind, its visits, its wire default).

use serde::{Deserialize, Serialize};

use crate::action::fields::{FieldKind, FieldMut, FieldRef, FieldType, FieldValue};
use crate::SameAsWritten;

macro_rules! units {
    ($($(#[$doc:meta])* $Unit:ident = $suffix:literal;)+) => {$(
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Default, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $Unit<T>(pub T);

        #[diagnostic::do_not_recommend]
        impl<T: FieldType> FieldType for $Unit<T> {
            const KIND: FieldKind = T::KIND;
            const UNIT: Option<&'static str> = Some($suffix);
        }

        impl<T: FieldValue> FieldValue for $Unit<T> {
            fn field_ref(&self) -> FieldRef<'_> {
                self.0.field_ref()
            }
            fn field_mut(&mut self) -> FieldMut<'_> {
                self.0.field_mut()
            }
        }

        impl<T: SameAsWritten> SameAsWritten for $Unit<T> {
            fn same_as_written(&self, other: &Self) -> bool {
                self.0.same_as_written(&other.0)
            }
        }
    )+};
}

units! {
    /// Milliseconds.
    Millis = "ms";
    /// Seconds.
    Seconds = "s";
    /// Percent.
    Percent = "%";
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_unit_is_written_as_its_bare_value_and_keeps_its_kind() {
        assert_eq!(serde_yaml::to_string(&Millis(250)).unwrap(), "250\n");
        assert_eq!(
            serde_yaml::from_str::<Seconds<f64>>("1.5").unwrap(),
            Seconds(1.5)
        );
        assert_eq!(<Percent<i32> as FieldType>::KIND, FieldKind::Number);
        assert_eq!(<Percent<i32> as FieldType>::UNIT, Some("%"));
        assert!(matches!(Millis(7).field_ref(), FieldRef::Int(7)));
    }
}
