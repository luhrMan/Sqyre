use crate::text::fuzzy_match_fold;

pub(crate) fn query_matches_name_or_tags(q: &str, name: &str, tags: &[String]) -> bool {
    if q.is_empty() {
        return true;
    }
    fuzzy_match_fold(q, name) || tags.iter().any(|t| fuzzy_match_fold(q, t))
}
