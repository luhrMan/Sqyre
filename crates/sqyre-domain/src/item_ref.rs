//! Item references: [`ItemRef`].
//!
//! An Image Search target or an overlay button's item names its program and
//! its item, `Program~Item`, with `~Variant` for one of the item's icons; or
//! it is one whole `{variable}` whose value, when the search runs, is item
//! references, one per line. The names compare by key.
//!
//! Reading cannot fail: text that is none of these (no program, a variable
//! inside other text, an empty part) is kept as written in
//! [`ItemRef::Malformed`], and validate reports it.

use crate::{
    kind, varref, EntityChange, EntityName, EntityRef, EntityTarget, Follow, PROGRAM_DELIMITER,
};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// An item in a program, or one of its icon variants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemTarget {
    pub item: EntityRef<kind::Item>,
    pub variant: Option<EntityName<kind::Variant>>,
}

/// One saved item reference.
#[derive(Clone, PartialEq, Eq)]
pub enum ItemRef {
    /// An item (or one of its variants), by program and name.
    Item(ItemTarget),
    /// A whole `{variable}`; its value is item references, one per line,
    /// read when the search runs.
    Var(EntityName<kind::Variable>),
    /// Text that is not a reference, kept as written for validate to report.
    Malformed(String),
}

impl ItemRef {
    /// `text` read as a reference; see the module docs.
    pub fn parse(text: &str) -> Self {
        if let Some(name) = varref::whole(text) {
            return Self::Var(EntityName::<kind::Variable>::new(name));
        }
        if varref::contains(text) {
            return Self::Malformed(text.to_string());
        }
        let parts: Vec<&str> = text.split(PROGRAM_DELIMITER).collect();
        if parts.iter().any(|part| part.trim().is_empty()) {
            return Self::Malformed(text.to_string());
        }
        match parts.as_slice() {
            [program, item] => Self::item(*program, *item),
            [program, item, variant] => Self::Item(ItemTarget {
                item: EntityRef::new(*program, *item),
                variant: Some(EntityName::new(*variant)),
            }),
            _ => Self::Malformed(text.to_string()),
        }
    }

    /// `item` in `program`.
    pub fn item(program: impl Into<String>, item: impl Into<String>) -> Self {
        Self::Item(ItemTarget {
            item: EntityRef::new(program, item),
            variant: None,
        })
    }

    /// The program this reference reaches into, when it names an
    /// item; a variable or malformed text names none.
    pub fn program(&self) -> Option<&EntityName<kind::Program>> {
        match self {
            Self::Item(target) => Some(&target.item.program),
            Self::Var(_) | Self::Malformed(_) => None,
        }
    }

    /// The wire text.
    pub fn to_wire(&self) -> String {
        match self {
            Self::Item(ItemTarget { item, variant }) => {
                let mut text = format!(
                    "{}{PROGRAM_DELIMITER}{}",
                    item.program.as_str(),
                    item.name.as_str()
                );
                if let Some(variant) = variant {
                    text.push_str(PROGRAM_DELIMITER);
                    text.push_str(variant.as_str());
                }
                text
            }
            Self::Var(name) => format!("{{{}}}", name.as_str()),
            Self::Malformed(text) => text.clone(),
        }
    }

    /// Follow `change`: rename what the reference names, or
    /// [`Follow::Clear`] when the change deletes its program, its item or
    /// its variant. A variable or malformed text names nothing.
    pub fn follow(&mut self, change: &EntityChange) -> Follow {
        let Self::Item(ItemTarget { item, variant }) = self else {
            return Follow::Untouched;
        };
        let EntityTarget::Variant {
            item: of_item,
            name,
        } = change.target()
        else {
            return item.follow(change);
        };
        let Some(variant) = variant else {
            return Follow::Untouched;
        };
        let named = item == of_item && variant == name;
        if !named {
            return Follow::Untouched;
        }
        match change {
            EntityChange::Deleted(_) => Follow::Clear,
            EntityChange::Renamed { to, .. } => {
                if variant.as_str() == to.name() {
                    return Follow::Untouched;
                }
                variant.as_mut().set(to.name());
                Follow::Renamed
            }
        }
    }
}

impl fmt::Debug for ItemRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Item(_) => write!(f, "ItemRef({:?})", self.to_wire()),
            Self::Var(name) => write!(f, "ItemRef::Var({:?})", name.as_str()),
            Self::Malformed(text) => write!(f, "ItemRef::Malformed({text:?})"),
        }
    }
}

impl Serialize for ItemRef {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.to_wire())
    }
}

impl<'de> Deserialize<'de> for ItemRef {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(Self::parse(&String::deserialize(deserializer)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_item_target_is_an_item_a_variant_or_one_variable() {
        let cases = [
            ("Game~Bag", "ItemRef(\"Game~Bag\")"),
            ("Game~Bag~Gold", "ItemRef(\"Game~Bag~Gold\")"),
            ("{Items}", "ItemRef::Var(\"Items\")"),
            ("Bag", "ItemRef::Malformed(\"Bag\")"),
            ("Game~{x}", "ItemRef::Malformed(\"Game~{x}\")"),
            ("Game~", "ItemRef::Malformed(\"Game~\")"),
            ("", "ItemRef::Malformed(\"\")"),
            ("A~B~C~D", "ItemRef::Malformed(\"A~B~C~D\")"),
        ];
        for (text, read) in cases {
            let parsed = ItemRef::parse(text);
            assert_eq!(format!("{parsed:?}"), read, "{text:?}");
            assert_eq!(parsed.to_wire(), text, "{text:?} writes as read");
        }
    }

    #[test]
    fn only_an_item_reference_names_its_program() {
        let game = Some(EntityName::<kind::Program>::new("Game"));
        assert_eq!(ItemRef::parse("Game~Bag").program(), game.as_ref());
        assert_eq!(ItemRef::parse("Game~Bag~Gold").program(), game.as_ref());
        assert_eq!(ItemRef::parse("{Items}").program(), None);
        assert_eq!(ItemRef::parse("Bag").program(), None);
        assert_eq!(ItemRef::parse("").program(), None);
    }

    #[test]
    fn a_target_follows_its_program_item_and_variant_by_key() {
        let mut target = ItemRef::parse("game~bag~gold");
        let rename = |target: EntityTarget, new_name: &str| EntityChange::renamed(target, new_name);
        let item = EntityTarget::of(crate::ProgramEntityKind::Item, "Game", "Bag");
        assert_eq!(target.follow(&rename(item, "Sack")), Follow::Renamed);
        let variant = EntityTarget::Variant {
            item: EntityRef::new("GAME", "SACK"),
            name: EntityName::new("GOLD"),
        };
        assert_eq!(
            target.follow(&rename(variant.clone(), "Amber")),
            Follow::Renamed
        );
        assert_eq!(target.to_wire(), "game~Sack~Amber");
        assert_eq!(
            target.follow(&EntityChange::Deleted(EntityTarget::Variant {
                item: EntityRef::new("Game", "Sack"),
                name: EntityName::new("amber"),
            })),
            Follow::Clear
        );
        let program = EntityTarget::Program(EntityName::new("GAME"));
        assert_eq!(
            ItemRef::item("game", "Bag").follow(&EntityChange::Deleted(program)),
            Follow::Clear
        );
        let mut var = ItemRef::parse("{Items}");
        let any = EntityTarget::Program(EntityName::new("Items"));
        assert_eq!(var.follow(&EntityChange::Deleted(any)), Follow::Untouched);
    }
}
