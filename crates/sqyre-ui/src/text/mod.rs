//! Text measurement, elision, and fuzzy matching for labels and pickers.

pub(crate) mod elide;
mod fuzzy;
mod measure;

pub(crate) use fuzzy::fuzzy_match_fold;
pub(crate) use measure::text_width;
