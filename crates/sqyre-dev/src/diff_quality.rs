//! `make diff-quality`: flags changes that weaken another gate (a lowered
//! coverage floor, a looser perf budget) and app or search changes that cite no
//! new Example Map test. Rules on the tree itself are tests:
//! `crates/sqyre-app/tests/architecture.rs`.

use std::collections::{BTreeSet, HashMap};
use std::fmt;
use std::sync::LazyLock;

use regex::Regex;

use crate::coverage_floors::{self, Floor, FLOORS};
use crate::git::{Git, GitError};

/// The most files a finding lists.
const LISTED_FILES: usize = 8;

#[derive(Debug, thiserror::Error)]
pub(crate) enum DiffError {
    #[error(transparent)]
    Git(#[from] GitError),
    #[error("commit not found: {rev}")]
    NoCommit { rev: String },
    #[error("cannot read {path}")]
    Read {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("{FLOORS} is not valid")]
    Floors(#[from] serde_json::Error),
}

/// What a diff ends at.
#[derive(Debug, PartialEq, Eq)]
enum End {
    Commit(String),
    /// The files as they are now, untracked ones included.
    Worktree,
}

/// The changes under review.
#[derive(Debug)]
pub(crate) struct Range {
    /// The commit both sides share, so a branch behind main is not judged on
    /// main's commits.
    base: String,
    end: End,
}

impl Range {
    /// From `base`, or where the branch left main, to `head`, or the worktree.
    /// CI passes an empty or all-zero base when a push has no previous tip.
    pub(crate) fn resolve(
        git: &Git,
        base: Option<&str>,
        head: Option<&str>,
    ) -> Result<Self, DiffError> {
        let given = base.filter(|base| !base.chars().all(|c| c == '0'));
        let base = match given {
            Some(base) => base.to_owned(),
            None => git.main_base()?.unwrap_or_else(|| "HEAD".to_owned()),
        };
        let base = commit(git, &base)?;
        let (tip, end) = match head {
            Some(head) => {
                let head = commit(git, head)?;
                (head.clone(), End::Commit(head))
            }
            None => ("HEAD".to_owned(), End::Worktree),
        };
        Ok(Self {
            base: git.merge_base(&base, &tip)?,
            end,
        })
    }
}

pub(crate) fn commit(git: &Git, rev: &str) -> Result<String, DiffError> {
    git.commit(rev)?.ok_or_else(|| DiffError::NoCommit {
        rev: rev.to_owned(),
    })
}

#[derive(Debug, PartialEq)]
pub(crate) enum Finding {
    FloorRemoved {
        name: String,
        floor: f64,
    },
    FloorLowered {
        name: String,
        old: f64,
        new: f64,
    },
    BudgetLoosened {
        path: String,
        old: f64,
        new: f64,
    },
    MultiplierLoosened {
        path: String,
        old: f64,
        new: f64,
    },
    /// App or search files changed, and no Example Map cites a new test.
    NoCitation {
        files: BTreeSet<String>,
    },
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Finding::FloorRemoved { name, floor } => {
                write!(f, "{FLOORS}: removed floor {name} ({floor:.1})")
            }
            Finding::FloorLowered { name, old, new } => {
                write!(f, "{FLOORS}: floor {name} decreased {old:.1} -> {new:.1}")
            }
            Finding::BudgetLoosened { path, old, new } => {
                write!(f, "{path}: perf_budget_secs loosened {old} -> {new}")
            }
            Finding::MultiplierLoosened { path, old, new } => write!(
                f,
                "{path}: perf_budget_secs debug multiplier loosened {old} -> {new}"
            ),
            Finding::NoCitation { files } => {
                let listed: Vec<&str> = files
                    .iter()
                    .take(LISTED_FILES)
                    .map(String::as_str)
                    .collect();
                let listed = listed.join(", ");
                write!(
                    f,
                    "UI or search change without a new docs/examples Test: citation ({listed}"
                )?;
                match files.len().saturating_sub(LISTED_FILES) {
                    0 => write!(f, ")"),
                    more => write!(f, " and {more} more)"),
                }
            }
        }
    }
}

/// Prints what is wrong with the range; false when anything is.
pub(crate) fn run(git: &Git, base: Option<&str>, head: Option<&str>) -> Result<bool, DiffError> {
    let findings = check(git, &Range::resolve(git, base, head)?)?;
    for finding in &findings {
        println!("diff-quality: {finding}");
    }
    if findings.is_empty() {
        println!("diff-quality: pass");
    }
    Ok(findings.is_empty())
}

/// One changed file: its path on each side, `None` where it does not exist.
#[derive(Debug, PartialEq, Eq)]
struct Change {
    old: Option<String>,
    new: Option<String>,
    /// Whether git tracks the file; `git diff` leaves out the ones it does not.
    tracked: bool,
}

pub(crate) fn check(git: &Git, range: &Range) -> Result<Vec<Finding>, DiffError> {
    let mut findings = Vec::new();
    let mut uncited = BTreeSet::new();
    let mut cited = false;
    for change in changes(git, range)? {
        let Some(path) = change.new.as_deref().or(change.old.as_deref()) else {
            continue;
        };
        let (Some(old), Some(new)) = (
            old_text(git, range, &change)?,
            new_text(git, range, &change)?,
        ) else {
            continue;
        };
        if is_rust(path) {
            budget_findings(path, &old, &new, &mut findings);
        }
        if path == FLOORS {
            let files = rust_files(git, range)?;
            floor_findings(&floors(&old)?, &floors(&new)?, &files, &mut findings);
        }
        if path.starts_with("docs/examples/") && path.ends_with(".md") {
            cited |= added_lines(&old, &new)
                .iter()
                .any(|line| cites_a_test(line));
        }
        // A deleted file needs no citation: when it was in use, the file that
        // declared it changes too, and that one needs it.
        if change.new.is_none() {
            continue;
        }
        let sides: BTreeSet<String> = [change.old, change.new].into_iter().flatten().collect();
        for side in sides {
            let changed = |side: &str| match change.tracked {
                true => more_than_spacing(git, range, side),
                false => Ok(!new.trim().is_empty()),
            };
            if needs_citation(&side) && changed(&side)? {
                uncited.insert(side);
            }
        }
    }
    if !uncited.is_empty() && !cited {
        findings.push(Finding::NoCitation { files: uncited });
    }
    Ok(findings)
}

fn changes(git: &Git, range: &Range) -> Result<Vec<Change>, GitError> {
    let mut args = vec!["diff", "-z", "--name-status", "-M", &range.base];
    if let End::Commit(head) = &range.end {
        args.push(head);
    }
    let mut changes = Vec::new();
    let mut entries = git.entries(&args)?.into_iter();
    while let (Some(status), Some(path)) = (entries.next(), entries.next()) {
        changes.push(match status.as_bytes().first() {
            Some(b'R' | b'C') => Change {
                old: Some(path),
                new: entries.next(),
                tracked: true,
            },
            Some(b'A') => Change {
                old: None,
                new: Some(path),
                tracked: true,
            },
            Some(b'D') => Change {
                old: Some(path),
                new: None,
                tracked: true,
            },
            _ => Change {
                old: Some(path.clone()),
                new: Some(path),
                tracked: true,
            },
        });
    }
    if range.end == End::Worktree {
        let untracked = git.entries(&["ls-files", "-z", "--others", "--exclude-standard"])?;
        changes.extend(untracked.into_iter().map(|path| Change {
            old: None,
            new: Some(path),
            tracked: false,
        }));
    }
    Ok(changes)
}

/// The file before the change, empty when there was none; `None` for a binary.
fn old_text(git: &Git, range: &Range, change: &Change) -> Result<Option<String>, DiffError> {
    let blob = match &change.old {
        Some(path) => git.blob(&range.base, path)?,
        None => None,
    };
    Ok(text(blob.unwrap_or_default()))
}

/// The file after the change, empty when there is none; `None` for a binary.
fn new_text(git: &Git, range: &Range, change: &Change) -> Result<Option<String>, DiffError> {
    let blob = match (&change.new, &range.end) {
        (None, _) => None,
        (Some(path), End::Commit(head)) => git.blob(head, path)?,
        (Some(path), End::Worktree) => {
            let file = git.dir().join(path);
            if file.is_file() {
                Some(std::fs::read(file).map_err(|source| DiffError::Read {
                    path: path.clone(),
                    source,
                })?)
            } else {
                None
            }
        }
    };
    Ok(text(blob.unwrap_or_default()))
}

fn text(bytes: Vec<u8>) -> Option<String> {
    (!bytes.contains(&0)).then(|| String::from_utf8_lossy(&bytes).into_owned())
}

fn is_rust(path: &str) -> bool {
    path.ends_with(".rs")
}

/// Every Rust file of the crates at the end of the range.
fn rust_files(git: &Git, range: &Range) -> Result<Vec<String>, GitError> {
    let mut files = match &range.end {
        End::Commit(head) => {
            git.entries(&["ls-tree", "-r", "-z", "--name-only", head, "--", "crates"])?
        }
        End::Worktree => {
            let mut files = git.entries(&[
                "ls-files",
                "-z",
                "--cached",
                "--others",
                "--exclude-standard",
                "--",
                "crates",
            ])?;
            files.retain(|file| git.dir().join(file).is_file());
            files
        }
    };
    files.retain(|file| is_rust(file));
    Ok(files)
}

fn floors(text: &str) -> Result<Vec<Floor>, serde_json::Error> {
    if text.is_empty() {
        return Ok(Vec::new());
    }
    coverage_floors::parse(text)
}

fn floor_findings(old: &[Floor], new: &[Floor], files: &[String], findings: &mut Vec<Finding>) {
    for was in old {
        match new.iter().find(|floor| floor.name == was.name) {
            Some(now) if now.floor < was.floor => findings.push(Finding::FloorLowered {
                name: was.name.clone(),
                old: was.floor,
                new: now.floor,
            }),
            Some(_) => {}
            // A floor may go when the code it measured is gone.
            None if files.iter().any(|file| was.covers(file)) => {
                findings.push(Finding::FloorRemoved {
                    name: was.name.clone(),
                    floor: was.floor,
                });
            }
            None => {}
        }
    }
}

static BUDGET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"perf_budget_secs\(([0-9]+(?:\.[0-9]+)?)\)").expect("valid pattern")
});
static MULTIPLIER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"release_secs\s*\*\s*([0-9]+(?:\.[0-9]+)?)").expect("valid pattern")
});

fn numbers(pattern: &Regex, text: &str) -> Vec<f64> {
    pattern
        .captures_iter(text)
        .filter_map(|found| found[1].parse().ok())
        .collect()
}

/// Compares the budgets of a file in order: the first old one with the first
/// new one, and so on.
fn budget_findings(path: &str, old: &str, new: &str, findings: &mut Vec<Finding>) {
    let path = || path.to_owned();
    for (old, new) in numbers(&BUDGET, old).into_iter().zip(numbers(&BUDGET, new)) {
        if new > old {
            findings.push(Finding::BudgetLoosened {
                path: path(),
                old,
                new,
            });
        }
    }
    let multipliers = (
        numbers(&MULTIPLIER, old).first().copied(),
        numbers(&MULTIPLIER, new).first().copied(),
    );
    if let (Some(old), Some(new)) = multipliers {
        if new > old {
            findings.push(Finding::MultiplierLoosened {
                path: path(),
                old,
                new,
            });
        }
    }
}

/// The lines `new` has more of than `old`, wherever they are.
fn added_lines<'a>(old: &str, new: &'a str) -> Vec<&'a str> {
    let mut left: HashMap<&str, usize> = HashMap::new();
    for line in old.lines() {
        *left.entry(line).or_default() += 1;
    }
    new.lines()
        .filter(|line| match left.get_mut(line) {
            Some(count) if *count > 0 => {
                *count -= 1;
                false
            }
            Some(_) | None => true,
        })
        .collect()
}

fn cites_a_test(line: &str) -> bool {
    line.split_once("Test:")
        .is_some_and(|(_, cited)| cited.contains("::"))
}

/// Whether a change to `path` can change what a user sees. The file may be in
/// no checkout, so test files are told by name.
fn needs_citation(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let is_test = name == "tests.rs"
        || name.ends_with("_tests.rs")
        || name.starts_with("test_")
        || path.contains("/tests/");
    is_rust(path)
        && !is_test
        && (path.starts_with("crates/sqyre-app/src/")
            || path.starts_with("crates/sqyre-executor/src/search/"))
}

/// Whether `path` changed by more than spacing and blank lines.
fn more_than_spacing(git: &Git, range: &Range, path: &str) -> Result<bool, GitError> {
    let mut args = vec![
        "diff",
        "-w",
        "--ignore-blank-lines",
        "--numstat",
        &range.base,
    ];
    if let End::Commit(head) = &range.end {
        args.push(head);
    }
    args.extend(["--", path]);
    let stat = git.text(&args)?;
    Ok(!stat.is_empty() && !stat.starts_with("0\t0\t"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::TestRepo;

    const APP: &str = "crates/sqyre-app/src/lib.rs";
    const SEARCH: &str = "crates/sqyre-executor/src/search/common.rs";
    const DOMAIN: &str = "crates/sqyre-domain/src/lib.rs";
    const TEMPLATE: &str = "crates/sqyre-match/src/template.rs";
    const MAP: &str = "docs/examples/ui/sample.md";

    fn floors_file(name: &str, floor: f64) -> String {
        format!(
            r#"{{ "targets": [{{ "name": "{name}", "path": "/sqyre-domain/", "floor": {floor:.1} }}] }}"#
        )
    }

    fn budgets(multiplier: f64, budget: f64) -> String {
        format!("fn a() {{ release_secs * {multiplier:.1}; perf_budget_secs({budget:.1}); }}\n")
    }

    /// A repository whose one commit every test starts from, and its id.
    fn repo() -> (TestRepo, String) {
        let repo = TestRepo::new();
        repo.write(DOMAIN, "fn domain() {}\n");
        repo.write(APP, "fn ui() {}\n");
        repo.write(SEARCH, "fn search() {}\n");
        repo.write(TEMPLATE, &budgets(10.0, 2.0));
        repo.write(FLOORS, &floors_file("domain", 83.0));
        repo.write(MAP, "Test: crates/sqyre-app/src/lib.rs::ui\n");
        let root = repo.commit("root");
        (repo, root)
    }

    fn check_range(repo: &TestRepo, base: Option<&str>, head: Option<&str>) -> Vec<Finding> {
        let range = Range::resolve(&repo.git, base, head).expect("range resolves");
        check(&repo.git, &range).expect("diff reads")
    }

    /// The findings of one commit that writes `files` on top of the root.
    fn findings(files: &[(&str, &str)]) -> Vec<Finding> {
        let (repo, root) = repo();
        for (path, text) in files {
            repo.write(path, text);
        }
        repo.commit("change");
        check_range(&repo, Some(&root), Some("HEAD"))
    }

    fn no_citation(files: &[&str]) -> Vec<Finding> {
        vec![Finding::NoCitation {
            files: files.iter().map(ToString::to_string).collect(),
        }]
    }

    #[test]
    fn a_change_outside_the_rules_passes() {
        assert_eq!(findings(&[(DOMAIN, "fn domain() {}\n// note\n")]), []);
    }

    #[test]
    fn a_floor_may_rise_but_not_fall() {
        assert_eq!(findings(&[(FLOORS, &floors_file("domain", 90.0))]), []);
        assert_eq!(
            findings(&[(FLOORS, &floors_file("domain", 80.0))]),
            [Finding::FloorLowered {
                name: "domain".to_owned(),
                old: 83.0,
                new: 80.0
            }]
        );
    }

    #[test]
    fn a_floor_goes_only_with_its_code() {
        let (repo, root) = repo();
        repo.write(FLOORS, &floors_file("other", 10.0));
        repo.commit("floor gone");
        assert_eq!(
            check_range(&repo, Some(&root), Some("HEAD")),
            [Finding::FloorRemoved {
                name: "domain".to_owned(),
                floor: 83.0
            }]
        );
        repo.git
            .bytes(&["rm", "-q", DOMAIN])
            .expect("git removes the crate");
        repo.commit("code gone");
        assert_eq!(check_range(&repo, Some(&root), Some("HEAD")), []);
    }

    #[test]
    fn perf_budgets_may_tighten_but_not_loosen() {
        assert_eq!(findings(&[(TEMPLATE, &budgets(10.0, 1.0))]), []);
        assert_eq!(
            findings(&[(TEMPLATE, &budgets(10.0, 3.0))]),
            [Finding::BudgetLoosened {
                path: TEMPLATE.to_owned(),
                old: 2.0,
                new: 3.0
            }]
        );
        assert_eq!(
            findings(&[(TEMPLATE, &budgets(12.0, 2.0))]),
            [Finding::MultiplierLoosened {
                path: TEMPLATE.to_owned(),
                old: 10.0,
                new: 12.0
            }]
        );
    }

    #[test]
    fn app_and_search_changes_need_a_new_citation() {
        let changed = "fn changed() {}\n";
        assert_eq!(findings(&[(APP, changed)]), no_citation(&[APP]));
        assert_eq!(findings(&[(SEARCH, changed)]), no_citation(&[SEARCH]));
        let map = "Test: crates/sqyre-app/src/lib.rs::ui\nTest: a/b.rs::again\n";
        assert_eq!(findings(&[(APP, changed), (MAP, map)]), []);
        // Moving a citation adds none.
        let map = "\nTest: crates/sqyre-app/src/lib.rs::ui\n";
        assert_eq!(findings(&[(APP, changed), (MAP, map)]), no_citation(&[APP]));
    }

    #[test]
    fn tests_and_spacing_need_no_citation() {
        assert_eq!(
            findings(&[
                ("crates/sqyre-app/src/tests.rs", "fn a() {}\n"),
                ("crates/sqyre-executor/src/search/tests/a.rs", "fn a() {}\n"),
                (APP, "\nfn ui()  {}\n"),
            ]),
            []
        );
    }

    #[test]
    fn a_deleted_file_needs_no_citation_but_its_declaration_does() {
        const PAGE: &str = "crates/sqyre-app/src/page.rs";
        for (declared, want) in [("", vec![]), ("mod page;\n", no_citation(&[APP]))] {
            let (repo, _) = repo();
            repo.write(APP, &format!("{declared}fn ui() {{}}\n"));
            repo.write(PAGE, "fn page() {}\n");
            let base = repo.commit("page");
            repo.git
                .bytes(&["rm", "-q", PAGE])
                .expect("git removes the file");
            repo.write(APP, "fn ui() {}\n");
            assert_eq!(check_range(&repo, Some(&base), None), want);
            repo.commit("page gone");
            assert_eq!(check_range(&repo, Some(&base), Some("HEAD")), want);
        }
    }

    #[test]
    fn a_moved_file_names_both_its_paths() {
        let (repo, root) = repo();
        let moved = "crates/sqyre-app/src/moved.rs";
        repo.git
            .bytes(&["mv", APP, moved])
            .expect("git moves the file");
        repo.commit("move");
        assert_eq!(
            check_range(&repo, Some(&root), Some("HEAD")),
            no_citation(&[APP, moved])
        );
    }

    #[test]
    fn a_floor_raised_only_on_main_is_not_lowered_by_the_branch() {
        let (repo, root) = repo();
        repo.write(FLOORS, &floors_file("domain", 90.0));
        let main = repo.commit("main raises");
        repo.git
            .bytes(&["checkout", "-q", "-b", "work", &root])
            .expect("git checkout");
        repo.write(DOMAIN, "fn domain() {}\n// branch\n");
        repo.commit("branch keeps");
        assert_eq!(check_range(&repo, Some(&main), Some("HEAD")), []);
    }

    #[test]
    fn the_worktree_counts_unstaged_and_untracked_files() {
        let (repo, root) = repo();
        let zeros = "0".repeat(40);
        repo.write("crates/sqyre-app/src/new.rs", "fn a() {}\n");
        for base in [None, Some(""), Some(zeros.as_str()), Some(root.as_str())] {
            assert_eq!(
                check_range(&repo, base, None),
                no_citation(&["crates/sqyre-app/src/new.rs"])
            );
        }
        repo.write("crates/sqyre-app/src/new.rs", "\n");
        assert_eq!(check_range(&repo, None, None), []);
        repo.write(FLOORS, &floors_file("domain", 80.0));
        assert_eq!(check_range(&repo, None, None).len(), 1);
    }

    #[test]
    fn an_unknown_base_is_an_error() {
        let (repo, _) = repo();
        assert!(matches!(
            Range::resolve(&repo.git, Some("gone"), None),
            Err(DiffError::NoCommit { .. })
        ));
    }

    #[test]
    fn a_long_list_of_files_says_how_many_it_leaves_out() {
        let files = (0..10).map(|i| format!("f{i}")).collect();
        assert_eq!(
            Finding::NoCitation { files }.to_string(),
            "UI or search change without a new docs/examples Test: citation \
             (f0, f1, f2, f3, f4, f5, f6, f7 and 2 more)"
        );
    }
}
