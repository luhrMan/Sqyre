use crate::window_types::WindowInfo;
use sqyre_ui::text::fuzzy_match_fold;

pub fn query_matches_name_or_tags(q: &str, name: &str, tags: &[String]) -> bool {
    if q.is_empty() {
        return true;
    }
    fuzzy_match_fold(q, name) || tags.iter().any(|t| fuzzy_match_fold(q, t))
}

pub(crate) fn query_matches_window(q: &str, w: &WindowInfo) -> bool {
    if q.is_empty() {
        return true;
    }
    fuzzy_match_fold(q, &w.title)
        || fuzzy_match_fold(q, &w.process_name)
        || fuzzy_match_fold(q, &w.process_path)
}
