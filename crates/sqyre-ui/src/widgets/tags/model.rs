//! Tag-path model: normalize, add/remove, signed filters, completion options.

use super::*;

/// Collapse `/`-separated tag paths: trim, drop empty segments, rejoin.
/// `" combat/pve/ "` → `"combat/pve"`; `"///"` → `""`.
pub fn normalize_tag_path(tag: &str) -> String {
    tag.split('/')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("/")
}

/// Process icon for a tag when the tag, or its first path segment, is a program name.
///
/// Signed filters (`+Game`, `−Game/raid`) use the bare name. Missing keys and an
/// absent map paint the tag with no icon.
pub(crate) fn program_icon_for_tag<'a, T>(
    icons: Option<&'a HashMap<String, T>>,
    tag: &str,
) -> Option<&'a T> {
    let icons = icons?;
    let bare = sqyre_domain::tag_filter_name(tag).unwrap_or_default();
    let bare = normalize_tag_path(&bare);
    if bare.is_empty() {
        return None;
    }
    if let Some(icon) = icons.get(&bare) {
        return Some(icon);
    }
    let root = bare.split('/').next().unwrap_or("");
    if root.is_empty() || root == bare {
        None
    } else {
        icons.get(root)
    }
}

/// True when `tag` equals `prefix` or is a nested path under it (`prefix/...`).
pub fn tag_is_under_or_eq(tag: &str, prefix: &str) -> bool {
    if prefix.is_empty() {
        return tag.is_empty();
    }
    tag == prefix
        || tag
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// True when `filters` contains `path` or an ancestor path that covers it.
pub(crate) fn filters_cover_path(filters: &[String], path: &str) -> bool {
    filters.iter().any(|f| tag_is_under_or_eq(path, f))
}

/// Filter `all_tags` by shared fuzzy subsequence match, excluding tags already present.
///
/// Empty `search` returns every unused tag (full dropdown on focus).
pub(crate) fn tag_completion_options(
    search: &str,
    already: &[String],
    all_tags: &[String],
) -> Vec<String> {
    let q = search.trim();
    all_tags
        .iter()
        .filter(|t| !already.iter().any(|c| c == *t))
        .filter(|t| crate::text::fuzzy_match_fold(q, t))
        .cloned()
        .collect()
}

/// Try to append a trimmed unique tag. Returns true when the list changed.
/// Paths are normalized (`a//b/` → `a/b`) so nested tags stay consistent.
pub(crate) fn try_add_tag(tags: &mut Vec<String>, raw: &str) -> bool {
    let t = normalize_tag_path(raw);
    if t.is_empty() || tags.iter().any(|x| normalize_tag_path(x) == t) {
        return false;
    }
    tags.push(t);
    true
}

/// Remove the first matching tag. Returns true when the list changed.
pub(crate) fn remove_tag(tags: &mut Vec<String>, tag: &str) -> bool {
    let before = tags.len();
    tags.retain(|t| t != tag);
    tags.len() != before
}

/// Try to append a signed Image Search tag filter (`+tag` / `-tag`).
///
/// Bare input defaults to include (`+`). If the same tag name already exists with
/// either polarity, the polarity is updated (or left unchanged) and returns whether
/// the list changed.
pub(crate) fn try_add_signed_tag_filter(tags: &mut Vec<String>, raw: &str) -> bool {
    let (include, name) = match sqyre_domain::parse_tag_filter(raw) {
        Some((inc, name)) => (inc, normalize_tag_path(&name)),
        None => {
            let name = normalize_tag_path(raw.trim().trim_start_matches(['+', '-']));
            (true, name)
        }
    };
    if name.is_empty() {
        return false;
    }
    let formatted = sqyre_domain::format_tag_filter(include, &name);
    if let Some(existing) = tags
        .iter_mut()
        .find(|t| sqyre_domain::tag_filter_name(t).as_deref() == Some(name.as_str()))
    {
        if *existing == formatted {
            return false;
        }
        *existing = formatted;
        return true;
    }
    tags.push(formatted);
    true
}

/// Toggle include/exclude polarity of a stored signed filter chip.
pub(crate) fn toggle_signed_tag_filter(tags: &mut [String], index: usize) -> bool {
    let Some(entry) = tags.get_mut(index) else {
        return false;
    };
    let Some((include, name)) = sqyre_domain::parse_tag_filter(entry) else {
        return false;
    };
    *entry = sqyre_domain::format_tag_filter(!include, &name);
    true
}

/// Filter `all_tags` by shared fuzzy subsequence match, excluding tag names already
/// present (ignoring `+`/`-` polarity on `already`).
///
/// Empty `search` returns every unused tag (full dropdown on focus).
pub(crate) fn tag_completion_options_signed(
    search: &str,
    already: &[String],
    all_tags: &[String],
) -> Vec<String> {
    let q = search.trim();
    let already_names: Vec<String> = already
        .iter()
        .filter_map(|t| tag_filter_bare_name(t))
        .collect();
    all_tags
        .iter()
        .filter(|t| !already_names.iter().any(|c| c == *t))
        .filter(|t| crate::text::fuzzy_match_fold(q, t))
        .cloned()
        .collect()
}

pub(super) fn tag_filter_bare_name(raw: &str) -> Option<String> {
    sqyre_domain::tag_filter_name(raw)
        .map(|n| normalize_tag_path(&n))
        .filter(|n| !n.is_empty())
}
