//! The name orders that a list's search offers (`lists.md`).

use std::cmp::Reverse;

use crate::NameKey;

crate::string_enum! {
    /// The order of a list that is by name.
    #[derive(Default)]
    pub enum ListSort {
        /// A–Z by name key.
        #[default]
        Ascending = "ascending" => "A to Z",
        /// Z–A by name key.
        Descending = "descending" => "Z to A",
    }
}

crate::string_enum! {
    /// The order of a list that has one of its own.
    #[derive(Default)]
    pub enum OwnSort {
        #[default]
        Own = "own" => "Own order",
        Ascending = "ascending" => "A to Z",
        Descending = "descending" => "Z to A",
    }
}

impl ListSort {
    /// Put `rows` in this order of their names. Those that tie stay in
    /// theirs.
    pub fn sort<T>(self, rows: &mut [T], name: impl Fn(&T) -> &str) {
        let key = |row: &T| NameKey::of(name(row));
        match self {
            Self::Ascending => rows.sort_by_cached_key(key),
            Self::Descending => rows.sort_by_cached_key(|row| Reverse(key(row))),
        }
    }
}

impl OwnSort {
    /// Put `rows`, which come in their own order, in this one.
    pub fn sort<T>(self, rows: &mut [T], name: impl Fn(&T) -> &str) {
        match self {
            Self::Own => {}
            Self::Ascending => ListSort::Ascending.sort(rows, name),
            Self::Descending => ListSort::Descending.sort(rows, name),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_sort_by_name_whatever_the_case() {
        let sorted = |sort: OwnSort| {
            let mut rows = ["farm", "Barn", "Field"];
            sort.sort(&mut rows, |row| row);
            rows
        };
        assert_eq!(sorted(OwnSort::Own), ["farm", "Barn", "Field"]);
        assert_eq!(sorted(OwnSort::Ascending), ["Barn", "farm", "Field"]);
        assert_eq!(sorted(OwnSort::Descending), ["Field", "farm", "Barn"]);
    }
}
