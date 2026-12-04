//! Variable-reference grammar: `{name}`.
//!
//! Only identifier-like names (`[A-Za-z_][A-Za-z0-9_]*`) match, so arbitrary
//! braces in typed text (JSON, code) are not treated as refs.
//!
//! A `{` immediately after `$` is not a reference, so `${name}` stays literal text.
//!
//! Escapes (so identifier-shaped literals survive expansion):
//!
//! - `{{` → literal `{`
//! - `}}` → literal `}`
//!
//! Use `{{name}}` for a literal `{name}`.

use std::collections::HashSet;

/// Byte index of `char_index` in `s`, or `s.len()` when past the end.
pub fn byte_index_from_char_index(s: &str, char_index: usize) -> usize {
    s.char_indices()
        .nth(char_index)
        .map(|(i, _)| i)
        .unwrap_or(s.len())
}

/// One plain-text or variable-reference segment of a string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub text: String,
    pub is_ref: bool,
    pub name: String,
}

#[derive(Clone)]
struct Match {
    start: usize,
    end: usize,
    name: String,
}

/// Identifier-like variable name: letter/underscore, then alnum/underscore.
pub fn is_ref_name(name: &str) -> bool {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Unescape `{{` / `}}` in plain (non-ref) text.
pub fn unescape_plain(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'{' && i + 1 < bytes.len() && bytes[i + 1] == b'{' {
            out.push('{');
            i += 2;
            continue;
        }
        if bytes[i] == b'}' && i + 1 < bytes.len() && bytes[i + 1] == b'}' {
            out.push('}');
            i += 2;
            continue;
        }
        let ch = text[i..].chars().next().expect("valid utf-8 offset");
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Collect `{name}` matches. A `{` after `$` is skipped, and `{{` is an escape.
///
/// Skips escaped forms so `{{name}}` is not a reference.
fn find_all_refs(text: &str) -> Vec<Match> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    // `}` lookups share one forward-only cursor, so each byte is scanned at
    // most once and adversarial `{{{…` input stays O(n) instead of O(n²).
    let mut close_cursor = 0usize;
    let mut pending_close: Option<usize> = None;
    macro_rules! close_from {
        ($from:expr) => {
            close_from(bytes, $from, &mut close_cursor, &mut pending_close)
        };
    }
    while i < bytes.len() {
        // `{{` starts a literal `{`, not a ref.
        if bytes[i] == b'{' && i + 1 < bytes.len() && bytes[i + 1] == b'{' {
            i += 2;
            continue;
        }
        if bytes[i] == b'{' {
            if i > 0 && bytes[i - 1] == b'$' {
                i += 1;
                continue;
            }
            match close_from!(i + 1) {
                Some(end) => {
                    let name = &text[i + 1..end];
                    if is_ref_name(name) {
                        out.push(Match {
                            start: i,
                            end: end + 1,
                            name: name.to_string(),
                        });
                        pending_close = None;
                        i = end + 1;
                        continue;
                    }
                }
                None => break,
            }
        }
        i += 1;
    }
    out
}

/// First `}` at or after `from`, reusing the forward-only `cursor`/`pending`
/// state so each byte is scanned at most once. `pending` caches the earliest
/// `}` at/after the last query — query positions only move forward, so it
/// stays valid until a match or escape skip consumes it (callers clear it).
fn close_from(
    bytes: &[u8],
    from: usize,
    cursor: &mut usize,
    pending: &mut Option<usize>,
) -> Option<usize> {
    if let Some(c) = *pending {
        if c >= from {
            return Some(c);
        }
    }
    let start = (*cursor).max(from);
    match bytes[start..]
        .iter()
        .position(|&b| b == b'}')
        .map(|p| start + p)
    {
        Some(pos) => {
            *cursor = pos + 1;
            *pending = Some(pos);
            Some(pos)
        }
        None => {
            *cursor = bytes.len();
            *pending = None;
            None
        }
    }
}

/// Reports whether `text` contains a `{name}` reference.
pub fn contains(text: &str) -> bool {
    if text.is_empty() {
        return false;
    }
    !find_all_refs(text).is_empty()
}

/// Distinct raw variable names referenced in `text` (untrimmed).
pub fn names(text: &str) -> Vec<String> {
    let mut set = HashSet::new();
    for m in find_all_refs(text) {
        set.insert(m.name);
    }
    set.into_iter().collect()
}

/// Splits `text` into plain and reference segments in document order.
pub fn segments(text: &str) -> Vec<Segment> {
    if text.is_empty() {
        return Vec::new();
    }
    let matches = find_all_refs(text);
    if matches.is_empty() {
        return vec![Segment {
            text: text.to_string(),
            is_ref: false,
            name: String::new(),
        }];
    }
    let mut segs = Vec::new();
    let mut last = 0;
    for m in &matches {
        if m.start > last {
            segs.push(Segment {
                text: text[last..m.start].to_string(),
                is_ref: false,
                name: String::new(),
            });
        }
        segs.push(Segment {
            text: text[m.start..m.end].to_string(),
            is_ref: true,
            name: m.name.clone(),
        });
        last = m.end;
    }
    if last < text.len() {
        segs.push(Segment {
            text: text[last..].to_string(),
            is_ref: false,
            name: String::new(),
        });
    }
    segs
}

/// Whether `text` references `name` (case-insensitive; whitespace inside braces OK).
pub fn references(text: &str, name: &str) -> bool {
    if text.is_empty() || name.is_empty() {
        return false;
    }
    let want = name.trim();
    find_all_refs(text)
        .iter()
        .any(|m| m.name.trim().eq_ignore_ascii_case(want))
}

/// Replaces `{old}` with `{new_name}`.
pub fn rename(s: &str, old_name: &str, new_name: &str) -> String {
    if s.is_empty() {
        return s.to_string();
    }
    let want = old_name.trim();
    let segs = segments(s);
    let mut out = String::with_capacity(s.len());
    for seg in segs {
        if !seg.is_ref || !seg.name.trim().eq_ignore_ascii_case(want) {
            out.push_str(&seg.text);
            continue;
        }
        out.push('{');
        out.push_str(new_name);
        out.push('}');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn contains_brace_refs_only() {
        assert!(contains("value {x}"));
        assert!(!contains("plain"));
        assert!(!contains("{"));
        assert!(!contains("wait ${delay}"));
    }

    #[test]
    fn names_dedups() {
        let mut n = names("{a} and {a} and {b}");
        n.sort();
        assert_eq!(n, vec!["a", "b"]);
    }

    #[test]
    fn dollar_brace_is_not_a_ref() {
        let segs = segments("pre ${foo} mid {bar} end");
        let refs: Vec<_> = segs.iter().filter(|s| s.is_ref).collect();
        assert_eq!(refs.len(), 1);
        assert_eq!(refs[0].name, "bar");
        assert!(names("pre ${foo} end").is_empty());
    }

    #[test]
    fn references_case_insensitive() {
        assert!(references("{Delay}", "delay"));
        assert!(references(" {Delay} ", "delay"));
        assert!(!references("{other}", "delay"));
        assert!(!references("${Delay}", "delay"));
    }

    #[test]
    fn bare_braces_ignore_non_identifiers() {
        assert!(!contains("json {\"a\":1}"));
        assert!(!contains("fmt {0}"));
        assert!(!contains("{not-a-var}"));
        assert!(contains("ok {foo}"));
        assert!(!contains("ok ${foo}"));
    }

    #[test]
    fn escaped_brace_refs_are_literal() {
        assert!(!contains("{{foo}}"));
        assert!(contains("mix {{foo}} and {bar}"));
        assert_eq!(names("mix {{foo}} and {bar}"), vec!["bar".to_string()]);
        assert_eq!(unescape_plain("{{foo}}"), "{foo}");
        assert_eq!(unescape_plain("a{{c}}d"), "a{c}d");
    }

    #[test]
    fn rename_rewrites_brace_refs() {
        assert_eq!(rename("x={Old} y={Old}", "old", "new"), "x={new} y={new}");
        assert_eq!(rename("x=${Old}", "old", "new"), "x=${Old}");
    }

    #[test]
    fn pathological_unclosed_refs_stay_linear() {
        let mut s = String::with_capacity(1_000_000);
        for _ in 0..1_000_000 {
            s.push('{');
        }
        assert!(!contains(&s));
        let mut big = "x".repeat(500_000);
        big.push_str("{real}");
        assert!(contains(&big));
        assert_eq!(names(&big), vec!["real".to_string()]);
    }

    #[test]
    fn nested_brace_shapes() {
        assert_eq!(names("{a{b}c}"), vec!["b".to_string()]);
        assert_eq!(names("${a{b}}"), vec!["b".to_string()]);
    }

    /// Strip braces and a trailing `$` so a generated prefix cannot turn `{name}`
    /// into the non-ref `${name}` form.
    fn sanitize_prop_prefix(prefix: &str) -> String {
        let mut prefix = prefix.replace(['{', '}'], "");
        while prefix.ends_with('$') {
            prefix.pop();
        }
        prefix
    }

    fn arb_var_name() -> impl Strategy<Value = String> {
        prop::string::string_regex("[a-zA-Z][a-zA-Z0-9_]{0,16}")
            .unwrap()
            .prop_filter("non-empty", |s| !s.is_empty())
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(128))]

        #[test]
        fn segments_join_to_original(
            prefix in ".*",
            name in arb_var_name(),
            suffix in ".*",
        ) {
            let prefix = sanitize_prop_prefix(&prefix);
            let suffix = suffix.replace(['{', '}'], "");
            let text = format!("{prefix}{{{name}}}{suffix}");
            let joined: String = segments(&text).into_iter().map(|s| s.text).collect();
            prop_assert!(contains(&text));
            prop_assert!(references(&text, &name));
            prop_assert_eq!(joined, text);
        }

        #[test]
        fn rename_roundtrip(
            name in arb_var_name(),
            new_name in arb_var_name(),
        ) {
            prop_assume!(name != new_name);
            let text = format!("x={{{name}}} y");
            let renamed = rename(&text, &name, &new_name);
            let new_ref = format!("{{{new_name}}}");
            let old_ref = format!("{{{name}}}");
            prop_assert!(renamed.contains(&new_ref));
            prop_assert!(!renamed.contains(&old_ref));
            let back = rename(&renamed, &new_name, &name);
            prop_assert_eq!(back, text);
        }

        #[test]
        fn expand_via_segments_is_prefix_value_suffix(
            prefix in "[^{}$]{0,12}",
            name in arb_var_name(),
            suffix in "[^{}$]{0,12}",
            value in "[^{}$]{0,16}",
        ) {
            let text = format!("{prefix}{{{name}}}{suffix}");
            let expanded: String = segments(&text)
                .into_iter()
                .map(|s| {
                    if s.is_ref {
                        value.clone()
                    } else {
                        unescape_plain(&s.text)
                    }
                })
                .collect();
            prop_assert_eq!(expanded, format!("{prefix}{value}{suffix}"));
            let renamed = rename(&text, &name, "other_name");
            prop_assert_eq!(renamed, format!("{prefix}{{other_name}}{suffix}"));
        }

        #[test]
        fn plain_text_has_no_refs(s in "[^{}]{0,64}") {
            prop_assert!(!contains(&s));
            prop_assert!(names(&s).is_empty());
            let segs = segments(&s);
            if s.is_empty() {
                prop_assert!(segs.is_empty());
            } else {
                prop_assert_eq!(segs.len(), 1);
                prop_assert!(!segs[0].is_ref);
                prop_assert_eq!(&segs[0].text, &s);
            }
        }
    }
    #[test]
    fn byte_index_from_char_index_counts_chars_and_clamps() {
        assert_eq!(byte_index_from_char_index("aé🙂b", 0), 0);
        assert_eq!(byte_index_from_char_index("aé🙂b", 1), 1);
        assert_eq!(byte_index_from_char_index("aé🙂b", 2), 3);
        assert_eq!(byte_index_from_char_index("aé🙂b", 3), 7);
        assert_eq!(byte_index_from_char_index("aé🙂b", 4), 8);
        assert_eq!(byte_index_from_char_index("aé🙂b", 99), 8);
        assert_eq!(byte_index_from_char_index("", 0), 0);
    }
}
