//! The one search-box query type: trimmed once, matched fuzzily.

use super::fuzzy::{fuzzy_any, fuzzy_match_fold};

/// A search field's text as every filter sees it: surrounding whitespace
/// trimmed, matched as a case-folding subsequence ([`fuzzy_match_fold`]).
///
/// Build it once from the raw field text and pass it down; filters never
/// trim or lowercase on their own. An empty query matches everything.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Query<'a>(&'a str);

impl<'a> Query<'a> {
    pub(crate) fn new(raw: &'a str) -> Self {
        Self(raw.trim())
    }

    /// The trimmed text (for copy such as "No match for …").
    pub(crate) fn as_str(self) -> &'a str {
        self.0
    }

    pub(crate) fn is_empty(self) -> bool {
        self.0.is_empty()
    }

    /// Whether `haystack` contains the query as a case-folded subsequence.
    pub(crate) fn matches(self, haystack: &str) -> bool {
        fuzzy_match_fold(self.0, haystack)
    }

    /// [`Self::matches`] against any of `haystacks`.
    pub(crate) fn matches_any<S: AsRef<str>>(self, haystacks: impl IntoIterator<Item = S>) -> bool {
        self.is_empty() || fuzzy_any(self.0, haystacks)
    }
}

#[cfg(test)]
mod tests {
    use super::Query;

    #[test]
    fn query_trims_and_folds_case() {
        let q = Query::new("  MgL ");
        assert_eq!(q.as_str(), "MgL");
        assert!(q.matches("magnifying-glass"));
        assert!(!q.matches("play"));
    }

    #[test]
    fn empty_query_matches_everything() {
        let q = Query::new("   ");
        assert!(q.is_empty());
        assert!(q.matches("anything"));
        assert!(q.matches_any([] as [&str; 0]));
    }

    #[test]
    fn matches_any_hits_when_one_haystack_does() {
        let q = Query::new("mgl");
        assert!(q.matches_any(["play", "magnifying-glass"]));
        assert!(!Query::new("zz").matches_any(["play", "magnifying-glass"]));
        assert!(!q.matches_any([] as [&str; 0]));
    }
}
