//! Subsequence fuzzy matching for search fields and pickers.

/// Subsequence fuzzy match: each needle char appears in order in haystack.
pub(super) fn fuzzy_match_fold(needle: &str, haystack: &str) -> bool {
    if needle.is_empty() {
        return true;
    }
    let mut hay = haystack.chars().flat_map(|c| c.to_lowercase());
    'outer: for nc in needle.chars().flat_map(|c| c.to_lowercase()) {
        for hc in hay.by_ref() {
            if hc == nc {
                continue 'outer;
            }
        }
        return false;
    }
    true
}

/// [`fuzzy_match_fold`] against any of `haystacks`.
pub(super) fn fuzzy_any<S: AsRef<str>>(
    needle: &str,
    haystacks: impl IntoIterator<Item = S>,
) -> bool {
    haystacks
        .into_iter()
        .any(|h| fuzzy_match_fold(needle, h.as_ref()))
}
