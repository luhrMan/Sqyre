//! Enforce the Example Map contract (docs/examples/README.md):
//! every `Test: path::fn` citation must point at a real `fn` in a real file.
//!
//! Citation form: `` `Test: <repo-relative-path>::<fn-name>` ``. `::` inside a
//! test path (`...::tests::name`, `...::tests::sub::name`) is tolerated; the
//! last `::` segment is the function name. Headless: reads only repo files.

use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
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

/// Returns `Some(problem)` if the citation does not resolve.
fn check_citation(root: &Path, citation: &str) -> Option<String> {
    let Some((rel_path, rest)) = citation.split_once("::") else {
        return Some(format!("malformed citation (no `::`): `{citation}`"));
    };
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
