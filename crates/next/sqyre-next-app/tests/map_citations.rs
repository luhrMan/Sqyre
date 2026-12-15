//! Enforce the Example Map contract (docs/examples/README.md): every
//! `Test: path::fn` citation must point at a real `fn` in a real file of the
//! new tree (`crates/next/`), every bullet under an `## Examples` heading
//! must carry one, and every backticked Rust name in a map must exist under
//! `crates/next/`.
//!
//! Citation form: `` `Test: <repo-relative-path>::<fn-name>` ``. `::` inside a
//! test path (`...::tests::name`, `...::tests::sub::name`) is tolerated; the
//! last `::` segment is the function name. Headless: reads only repo files.

use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .expect("canonicalize repo root")
}

fn collect_markdown(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("read_dir").flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_markdown(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "md") {
            out.push(path);
        }
    }
}

/// Returns `Some(problem)` if the citation does not resolve in the new tree.
fn check_citation(root: &Path, citation: &str) -> Option<String> {
    let Some((rel_path, rest)) = citation.split_once("::") else {
        return Some(format!("malformed citation (no `::`): `{citation}`"));
    };
    if !rel_path.starts_with("crates/next/") {
        return Some(format!(
            "`{rel_path}` is not in the new tree (crates/next/)"
        ));
    }
    let fn_name = rest.rsplit("::").next().unwrap_or(rest);
    let file = root.join(rel_path);
    let Ok(source) = fs::read_to_string(&file) else {
        return Some(format!("missing file `{rel_path}` (cites fn `{fn_name}`)"));
    };
    if fn_defined(&source, fn_name) {
        None
    } else {
        Some(format!("fn `{fn_name}` not found in `{rel_path}`"))
    }
}

/// `fn NAME` followed by a non-identifier byte (`(`, `<`, ` `, `{`, ...).
fn fn_defined(source: &str, name: &str) -> bool {
    let needle = format!("fn {name}");
    let bytes = source.as_bytes();
    let mut from = 0;
    while let Some(idx) = source[from..].find(&needle).map(|i| from + i) {
        let after = idx + needle.len();
        let boundary =
            after >= bytes.len() || !(bytes[after].is_ascii_alphanumeric() || bytes[after] == b'_');
        if boundary {
            return true;
        }
        from = after;
    }
    false
}

#[test]
fn every_example_test_citation_resolves() {
    let root = repo_root();
    let examples = root.join("docs/examples");
    let mut files = Vec::new();
    collect_markdown(&examples, &mut files);
    assert!(
        !files.is_empty(),
        "no example maps found under docs/examples"
    );

    let mut problems = Vec::new();
    let mut checked = 0usize;
    for file in &files {
        let text = fs::read_to_string(file).expect("read markdown");
        for (lineno, line) in text.lines().enumerate() {
            let mut rest = line;
            while let Some(start) = rest.find("`Test: ") {
                let after = &rest[start + "`Test: ".len()..];
                let Some(end) = after.find('`') else { break };
                let citation = &after[..end];
                // Real citations point at a `.rs` file; skip `Test: path::fn`
                // used in prose about the contract itself.
                let is_citation = citation
                    .split_once("::")
                    .is_some_and(|(rel_path, _)| rel_path.ends_with(".rs"));
                if is_citation {
                    checked += 1;
                    if let Some(problem) = check_citation(&root, citation) {
                        problems.push(format!("{}:{}: {problem}", file.display(), lineno + 1));
                    }
                }
                rest = &after[end + 1..];
            }
        }
    }

    assert!(checked > 0, "no `Test:` citations found in docs/examples");
    assert!(
        problems.is_empty(),
        "broken Example Map test citations ({checked} checked):\n{}",
        problems.join("\n")
    );
}

/// Top-level bullets (`- ` at column 0) inside `## Examples` (and its `###`
/// subsections, up to the next `## `) whose block has no `` `Test: `` citation.
/// A block runs from its bullet to the next bullet, heading, or blank line.
fn uncited_examples(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut in_examples = false;
    let mut open: Option<(usize, String, bool)> = None;
    let close = |open: &mut Option<(usize, String, bool)>, out: &mut Vec<(usize, String)>| {
        if let Some((lineno, bullet, false)) = open.take() {
            out.push((lineno, bullet));
        }
    };
    for (idx, line) in text.lines().enumerate() {
        let is_heading = line.starts_with('#');
        if is_heading || line.trim().is_empty() || line.starts_with("- ") {
            close(&mut open, &mut out);
        }
        if line.starts_with("## ") {
            in_examples = line.trim_end() == "## Examples";
            continue;
        }
        if !in_examples || is_heading {
            continue;
        }
        if line.starts_with("- ") {
            open = Some((idx + 1, line.to_owned(), line.contains("`Test: ")));
        } else if let Some((_, _, cited)) = open.as_mut() {
            *cited |= line.contains("`Test: ");
        }
    }
    close(&mut open, &mut out);
    out
}

#[test]
fn uncited_examples_finds_bullets_without_a_test() {
    let text = "## Rules\n\n- a rule\n\n## Examples\n\n### Sub\n\n- cited\n  `Test: a.rs::f`\n- bare\n\n## Out of scope\n\n- other\n";
    assert_eq!(uncited_examples(text), vec![(11, "- bare".to_owned())]);
}

/// Whether `text` has an `## Examples` section citing at least one test
/// (parity gate 1: a map whose examples are all gone must fail, not pass
/// vacuously).
fn examples_cite_a_test(text: &str) -> bool {
    let mut in_examples = false;
    for line in text.lines() {
        if line.starts_with("## ") {
            in_examples = line.trim_end() == "## Examples";
            continue;
        }
        if in_examples && line.contains("`Test: ") {
            return true;
        }
    }
    false
}

#[test]
fn examples_cite_a_test_reads_the_examples_section_only() {
    assert!(examples_cite_a_test(
        "## Rules\n\n- `Test: a.rs::f`\n\n## Examples\n\n- one\n  `Test: a.rs::f`\n"
    ));
    assert!(!examples_cite_a_test(
        "## Rules\n\n- `Test: a.rs::f`\n\n## Examples\n\n- bare\n"
    ));
    assert!(!examples_cite_a_test("## Rules\n\n- a rule\n"));
}

#[test]
fn every_map_has_cited_examples() {
    let root = repo_root();
    let mut files = Vec::new();
    collect_markdown(&root.join("docs/examples"), &mut files);
    let mut problems = Vec::new();
    for file in &files {
        // The contract itself (docs/examples/README.md) is not a map.
        if file.file_name().is_some_and(|name| name == "README.md") {
            continue;
        }
        let text = fs::read_to_string(file).expect("read markdown");
        if !examples_cite_a_test(&text) {
            problems.push(format!(
                "{}: no `## Examples` section citing a test",
                file.display()
            ));
        }
    }
    assert!(
        problems.is_empty(),
        "Example Maps without cited examples:\n{}",
        problems.join("\n")
    );
}

#[test]
fn every_example_cites_a_test() {
    let root = repo_root();
    let mut files = Vec::new();
    collect_markdown(&root.join("docs/examples"), &mut files);
    let mut problems = Vec::new();
    for file in &files {
        let text = fs::read_to_string(file).expect("read markdown");
        for (lineno, bullet) in uncited_examples(&text) {
            problems.push(format!("{}:{lineno}: {bullet}", file.display()));
        }
    }
    assert!(
        problems.is_empty(),
        "Example Map examples without a `Test:` citation:\n{}",
        problems.join("\n")
    );
}

/// Every identifier-like word in the workspace's Rust sources.
fn rust_words(dir: &Path, out: &mut std::collections::HashSet<String>) {
    for entry in fs::read_dir(dir).expect("read_dir").flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_words(&path, out);
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            let source = fs::read_to_string(&path).expect("read rust source");
            out.extend(
                source
                    .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .filter(|word| !word.is_empty())
                    .map(str::to_owned),
            );
        }
    }
}

/// The last path segment of a backticked span that names code: a Rust path
/// (`a::B`, `snake_case`, `CamelCase`, optionally ending in a `*` wildcard).
/// Prose, keys, chords and sample values (`{var}`, `ctrl+a`, `Delete`) are not
/// code names and yield `None`.
fn code_name(span: &str) -> Option<&str> {
    let ident = |s: &str| {
        let mut chars = s.chars();
        chars
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    let segments: Vec<&str> = span.split("::").collect();
    let last = *segments.last()?;
    let last_ident = last.strip_suffix('*').unwrap_or(last);
    if !segments[..segments.len() - 1].iter().all(|s| ident(s)) || !ident(last_ident) {
        return None;
    }
    let camel = last_ident
        .chars()
        .zip(last_ident.chars().skip(1))
        .any(|(a, b)| a.is_ascii_lowercase() && b.is_ascii_uppercase());
    (segments.len() > 1 || last_ident.contains('_') || camel).then_some(last)
}

#[test]
fn code_name_picks_rust_paths_only() {
    assert_eq!(code_name("layout::ListView"), Some("ListView"));
    assert_eq!(code_name("search_row"), Some("search_row"));
    assert_eq!(code_name("RADIUS_*"), Some("RADIUS_*"));
    assert_eq!(code_name("CommandKind"), Some("CommandKind"));
    for prose in [
        "{var}",
        "ctrl+a",
        "Delete",
        "General~Monitor 1",
        "h::",
        "-",
        "+N",
    ] {
        assert_eq!(code_name(prose), None, "{prose}");
    }
}

/// Code names inside a map's `## Story` and `## Rules` sections (up to the next
/// `## `), as (1-based line, span). Maps hold behavior only; code names belong
/// in the examples' test citations.
fn code_names_in_behavior(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut in_behavior = false;
    for (idx, line) in text.lines().enumerate() {
        if line.starts_with("## ") {
            let heading = line.trim_end();
            in_behavior = heading == "## Story" || heading == "## Rules";
            continue;
        }
        if !in_behavior {
            continue;
        }
        for span in line.split('`').skip(1).step_by(2) {
            if code_name(span).is_some() {
                out.push((idx + 1, span.to_owned()));
            }
        }
    }
    out
}

#[test]
fn code_names_in_behavior_reads_story_and_rules_only() {
    let text = "## Story\n\nUses `ListView`.\n\n## Rules\n\n- Keys `ctrl+a` and `search_row`.\n\n## Examples\n\n- `CommandKind`\n  `Test: a.rs::f`\n";
    assert_eq!(
        code_names_in_behavior(text),
        vec![(3, "ListView".to_owned()), (7, "search_row".to_owned())]
    );
}

#[test]
fn story_and_rules_name_no_code() {
    let root = repo_root();
    let mut files = Vec::new();
    collect_markdown(&root.join("docs/examples"), &mut files);
    let mut problems = Vec::new();
    for file in &files {
        let text = fs::read_to_string(file).expect("read markdown");
        for (lineno, span) in code_names_in_behavior(&text) {
            problems.push(format!("{}:{lineno}: `{span}`", file.display()));
        }
    }
    assert!(
        problems.is_empty(),
        "Example Map Story and Rules name code (maps hold behavior only; \
         name code in an example's `Test:` citation instead):\n{}",
        problems.join("\n")
    );
}

#[test]
fn every_code_name_in_a_map_exists() {
    let root = repo_root();
    let mut words = std::collections::HashSet::new();
    rust_words(&root.join("crates/next"), &mut words);
    let mut files = Vec::new();
    collect_markdown(&root.join("docs/examples"), &mut files);
    let mut problems = Vec::new();
    for file in &files {
        let text = fs::read_to_string(file).expect("read markdown");
        for (lineno, line) in text.lines().enumerate() {
            for span in line.split('`').skip(1).step_by(2) {
                if span.starts_with("Test: ") {
                    continue;
                }
                let Some(name) = code_name(span) else {
                    continue;
                };
                let found = match name.strip_suffix('*') {
                    Some(prefix) => words.iter().any(|w| w.starts_with(prefix)),
                    None => words.contains(name),
                };
                if !found {
                    problems.push(format!("{}:{}: `{span}`", file.display(), lineno + 1));
                }
            }
        }
    }
    assert!(
        problems.is_empty(),
        "Example Maps name code that is not in crates/next/:\n{}",
        problems.join("\n")
    );
}
