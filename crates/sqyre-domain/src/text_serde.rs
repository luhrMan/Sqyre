//! Serde for a type saved as one string that reads back from any text.

/// Saves `$Name` as the text its method `$write` gives, and reads it with
/// `$read`, which takes the `String` and cannot fail. A type that refuses
/// some texts, or is not always a string, writes its own impls.
macro_rules! text_serde {
    ($Name:ident $(<$K:ident: $Bound:path>)?, $write:ident, $read:expr) => {
        impl$(<$K: $Bound>)? serde::Serialize for $Name$(<$K>)? {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(&self.$write())
            }
        }

        impl<'de, $($K: $Bound)?> serde::Deserialize<'de> for $Name$(<$K>)? {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                <String as serde::Deserialize>::deserialize(deserializer).map($read)
            }
        }
    };
}
pub(crate) use text_serde;
