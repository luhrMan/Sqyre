use crate::text::{fuzzy_any, fuzzy_match_fold};

pub(crate) fn query_matches_name_or_tags(q: &str, name: &str, tags: &[String]) -> bool {
    if q.is_empty() {
        return true;
    }
    fuzzy_match_fold(q, name) || fuzzy_any(q, tags)
}
