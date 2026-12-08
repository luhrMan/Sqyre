use crate::text::Query;

pub(crate) fn query_matches_name_or_tags(q: Query<'_>, name: &str, tags: &[String]) -> bool {
    q.matches(name) || q.matches_any(tags)
}
