//! Text measurement, elision, and fuzzy matching for labels and pickers.

pub mod elide;
mod fuzzy;
mod measure;

pub use fuzzy::fuzzy_match_fold;
pub use measure::text_width;
