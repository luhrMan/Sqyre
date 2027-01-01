//! `make coverage-floors`: fails when line coverage drops below a floor in
//! `scripts/coverage-floors.json`. Lines only tests compile are not counted:
//! they always run, so they would lift every percentage.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;

use serde::Deserialize;

use crate::build;
use crate::clean_sweep;
use crate::files::{existing, modified, read, FileContext, FileError};
use crate::lcov::{self, FileLines};
use crate::test_code::{CrateSources, SourceError};

pub(crate) const FLOORS: &str = "scripts/coverage-floors.json";

/// The crates the floors name, instrumented when no report is given.
const CRATES: &[&str] = &[
    "sqyre-vision",
    "sqyre-input",
    "sqyre-capture",
    "sqyre-probe",
    "sqyre-domain",
    "sqyre-serialize",
    "sqyre-validate",
    "sqyre-persist",
    "sqyre-ports",
    "sqyre-bridges",
    "sqyre-executor",
    "sqyre-theme",
    "sqyre-ui",
    "sqyre-app",
    "sqyre-overlay",
];

#[derive(Debug, thiserror::Error)]
pub(crate) enum FloorsError {
    #[error(transparent)]
    File(#[from] FileError),
    #[error("{FLOORS} is not valid")]
    Config(#[from] serde_json::Error),
    #[error(transparent)]
    Report(#[from] lcov::BadRecord),
    #[error(transparent)]
    Source(#[from] SourceError),
    #[error("cannot start cargo llvm-cov")]
    Start(#[source] io::Error),
    #[error(
        "cargo llvm-cov failed ({0}). If it is not installed: \
         rustup component add llvm-tools-preview; cargo install cargo-llvm-cov --locked"
    )]
    LlvmCov(ExitStatus),
}

#[derive(Debug, Deserialize)]
struct Config {
    targets: Vec<Floor>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct Floor {
    pub(crate) name: String,
    /// Which files count: a file name (`diag.rs`, not `mem_diag.rs`), or a part
    /// of the path starting at a directory (`src/settings/`, `/sqyre-domain/`).
    path: String,
    /// The lowest line coverage allowed, in percent.
    pub(crate) floor: f64,
}

impl Floor {
    /// Whether `file`, a path below some directory, is one this floor measures.
    pub(crate) fn covers(&self, file: &str) -> bool {
        if self.path.contains('/') {
            file.contains(&format!("/{}", self.path.trim_start_matches('/')))
        } else {
            file.rsplit('/').next() == Some(&self.path)
        }
    }
}

/// The floors of a `coverage-floors.json`.
pub(crate) fn parse(text: &str) -> Result<Vec<Floor>, serde_json::Error> {
    serde_json::from_str(text).map(|config: Config| config.targets)
}

/// Shipped lines, and how many of them ran.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Tally {
    covered: usize,
    total: usize,
}

impl Tally {
    /// `None` when there is nothing to cover.
    fn percent(self) -> Option<f64> {
        (self.total > 0).then_some(100.0 * self.covered as f64 / self.total as f64)
    }
}

/// Prints every floor's result; false when one is not met. Reuses a fresh
/// `target/coverage/lcov.info` when no lcov `report` is given.
pub(crate) fn run(root: &Path, report: Option<&Path>) -> Result<bool, FloorsError> {
    let floors = parse(&read(&root.join(FLOORS))?)?;
    let report = match report {
        Some(path) => {
            println!("Reusing coverage report: {}", path.display());
            read(path)?
        }
        None => match fresh_report(root, &default_report(root))? {
            Some(path) => {
                println!("Reusing coverage report: {}", path.display());
                read(&path)?
            }
            None => measure(root)?,
        },
    };
    let report = lcov::parse(&report)?;
    let files = shipped_lines(&report)?;

    println!("Coverage floors (line %, test code excluded):");
    let mut met = true;
    for floor in &floors {
        let (ok, line) = judge(floor, &files);
        met &= ok;
        println!("  {line}");
    }
    if met {
        println!("All coverage floors met.");
    } else {
        eprintln!("One or more coverage floors were not met.");
    }
    Ok(met)
}

/// The report `make coverage` writes.
fn default_report(root: &Path) -> PathBuf {
    build::target_dir(root).join("coverage/lcov.info")
}

/// `report` when it is at least as new as the sources.
fn fresh_report(root: &Path, report: &Path) -> Result<Option<PathBuf>, FileError> {
    let Some(written) = modified(report)? else {
        return Ok(None);
    };
    if written >= newest_input(root)? {
        Ok(Some(report.to_path_buf()))
    } else {
        Ok(None)
    }
}

/// The newest write among the files a coverage report depends on.
fn newest_input(root: &Path) -> Result<std::time::SystemTime, FileError> {
    let mut newest = std::time::SystemTime::UNIX_EPOCH;
    for path in [
        root.join("Cargo.toml"),
        root.join("Cargo.lock"),
        root.join(FLOORS),
    ] {
        if let Some(time) = modified(&path)? {
            newest = newest.max(time);
        }
    }
    newest_under(&root.join("crates"), &mut newest)?;
    Ok(newest)
}

fn newest_under(dir: &Path, newest: &mut std::time::SystemTime) -> Result<(), FileError> {
    let Some(entries) = existing("read", dir, std::fs::read_dir(dir))? else {
        return Ok(());
    };
    for entry in entries {
        let entry = entry.during("read", dir)?;
        let path = entry.path();
        let kind = entry.file_type().during("read", &path)?;
        if kind.is_dir() {
            newest_under(&path, newest)?;
        } else if let Some(time) = modified(&path)? {
            *newest = (*newest).max(time);
        }
    }
    Ok(())
}

/// Clears what an earlier coverage run would add to the next report: its counters
/// and the tests and programs it linked. `cargo llvm-cov` reports on every one it
/// finds, so the code of an outdated one would count as never run.
pub(crate) fn clean(root: &Path) -> Result<(), FloorsError> {
    let clean = build::cargo(root)
        .args(["llvm-cov", "clean", "--profraw-only"])
        .status()
        .map_err(FloorsError::Start)?;
    if !clean.success() {
        return Err(FloorsError::LlvmCov(clean));
    }
    clean_sweep::remove_linked(&build::target_dir(root).join("llvm-cov-target"))?;
    Ok(())
}

/// Runs the instrumented tests of [`CRATES`] and returns their lcov report.
fn measure(root: &Path) -> Result<String, FloorsError> {
    println!("Running llvm-cov for the crates with floors...");
    clean(root)?;
    let dir = tempfile::tempdir().map_err(FloorsError::Start)?;
    let report = dir.path().join("lcov.info");
    let status = build::cargo(root)
        .arg("llvm-cov")
        .args(CRATES.iter().flat_map(|name| ["-p", name]))
        .args(["--no-clean", "--lcov", "-q", "--output-path"])
        .arg(&report)
        .status()
        .map_err(FloorsError::Start)?;
    if !status.success() {
        return Err(FloorsError::LlvmCov(status));
    }
    Ok(read(&report)?)
}

/// The tally of each reported file, without its test-only lines.
fn shipped_lines(files: &[FileLines]) -> Result<Vec<(&str, Tally)>, SourceError> {
    let mut crates: HashMap<PathBuf, CrateSources> = HashMap::new();
    let mut tallies = Vec::new();
    for file in files {
        let path = Path::new(&file.path);
        let Some(root) = path
            .ancestors()
            .skip(1)
            .find(|dir| dir.join("Cargo.toml").is_file())
        else {
            return Err(SourceError::Unreachable {
                path: path.to_path_buf(),
            });
        };
        if !crates.contains_key(root) {
            crates.insert(root.to_path_buf(), CrateSources::read(root)?);
        }
        let test_lines = crates[root].test_lines(path)?;
        let mut tally = Tally::default();
        for (line, hits) in &file.hits {
            if !test_lines.contains(*line) {
                tally.total += 1;
                tally.covered += usize::from(*hits > 0);
            }
        }
        tallies.push((file.path.as_str(), tally));
    }
    Ok(tallies)
}

/// Whether `floor` is met, and the line that says so.
fn judge(floor: &Floor, files: &[(&str, Tally)]) -> (bool, String) {
    let mut sum = Tally::default();
    for (_, tally) in files.iter().filter(|(file, _)| floor.covers(file)) {
        sum.covered += tally.covered;
        sum.total += tally.total;
    }
    let Floor { name, path, floor } = floor;
    let Some(percent) = sum.percent() else {
        return (
            false,
            format!("FAIL {name}: no lines matched path '{path}'"),
        );
    };
    let ok = percent >= *floor;
    let mark = if ok { "ok  " } else { "FAIL" };
    let Tally { covered, total } = sum;
    (
        ok,
        format!("{mark} {name}: {percent:5.1}% ({covered}/{total}) — floor {floor:.1}%"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn floor(path: &str, floor: f64) -> Floor {
        Floor {
            name: "x".to_owned(),
            path: path.to_owned(),
            floor,
        }
    }

    #[test]
    fn a_path_matches_at_a_directory_boundary() {
        assert!(floor("diag.rs", 0.0).covers("/w/crates/a/src/diag.rs"));
        assert!(!floor("diag.rs", 0.0).covers("/w/crates/a/src/mem_diag.rs"));
        assert!(floor("a/src/set/", 0.0).covers("/w/crates/a/src/set/x.rs"));
        assert!(!floor("a/src/set/", 0.0).covers("/w/crates/aa/src/set/x.rs"));
        assert!(floor("/a/", 0.0).covers("/w/crates/a/src/x.rs"));
    }

    #[test]
    fn a_floor_sums_its_files_and_may_be_met_exactly() {
        let files = [
            (
                "/w/a/x.rs",
                Tally {
                    covered: 1,
                    total: 2,
                },
            ),
            (
                "/w/a/y.rs",
                Tally {
                    covered: 2,
                    total: 2,
                },
            ),
            (
                "/w/b/z.rs",
                Tally {
                    covered: 0,
                    total: 9,
                },
            ),
        ];
        assert_eq!(
            judge(&floor("/a/", 75.0), &files),
            (true, "ok   x:  75.0% (3/4) — floor 75.0%".to_owned())
        );
        assert!(!judge(&floor("/a/", 75.1), &files).0);
    }

    #[test]
    fn a_floor_that_names_no_lines_fails() {
        assert!(!judge(&floor("/gone/", 0.0), &[]).0);
    }

    #[test]
    fn test_lines_leave_the_tally() {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::create_dir(dir.path().join("src")).expect("src dir");
        std::fs::write(dir.path().join("Cargo.toml"), "").expect("manifest");
        let lib = dir.path().join("src/lib.rs");
        std::fs::write(&lib, "fn a() {}\nfn b() {}\n#[cfg(test)]\nfn c() {}\n").expect("lib.rs");
        let report = [FileLines {
            path: lib.to_string_lossy().replace('\\', "/"),
            hits: [(1, 3), (2, 0), (4, 7)].into(),
        }];
        let tallies = shipped_lines(&report).expect("sources read");
        assert_eq!(
            tallies[0].1,
            Tally {
                covered: 1,
                total: 2
            }
        );
    }

    fn write_inputs(root: &Path) {
        std::fs::create_dir(root.join("crates")).expect("crates");
        std::fs::create_dir_all(root.join("coverage")).expect("coverage");
        std::fs::create_dir(root.join("scripts")).expect("scripts");
        std::fs::write(root.join("Cargo.toml"), "").expect("manifest");
        std::fs::write(root.join("Cargo.lock"), "").expect("lock");
        std::fs::write(root.join(FLOORS), "{}").expect("floors");
        std::fs::write(root.join("crates/lib.rs"), "").expect("source");
    }

    fn set_time(path: &Path, time: std::time::SystemTime) {
        // Windows refuses to set the time through a read-only `File::open`.
        std::fs::set_times(path, std::fs::FileTimes::new().set_modified(time)).expect("mtime");
    }

    fn set_tree(root: &Path, time: std::time::SystemTime) {
        for path in [
            root.join("Cargo.toml"),
            root.join("Cargo.lock"),
            root.join(FLOORS),
            root.join("crates/lib.rs"),
        ] {
            set_time(&path, time);
        }
    }

    #[test]
    fn a_missing_report_is_not_fresh() {
        let dir = tempfile::tempdir().expect("temp dir");
        write_inputs(dir.path());
        let report = dir.path().join("coverage/lcov.info");
        assert_eq!(fresh_report(dir.path(), &report).expect("fresh"), None);
    }

    #[test]
    fn a_report_newer_than_the_sources_is_fresh() {
        let dir = tempfile::tempdir().expect("temp dir");
        let root = dir.path();
        write_inputs(root);
        let report = root.join("coverage/lcov.info");
        std::fs::write(&report, "").expect("report");
        let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(10);
        let new = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(20);
        set_tree(root, old);
        set_time(&report, new);
        assert_eq!(
            fresh_report(root, &report).expect("fresh"),
            Some(report.clone())
        );
        set_time(
            &root.join("crates/lib.rs"),
            new + std::time::Duration::from_secs(1),
        );
        assert_eq!(fresh_report(root, &report).expect("stale"), None);
    }

    #[test]
    fn the_checked_in_floors_name_only_measured_crates() {
        let text = read(&crate::workspace_root().join(FLOORS)).expect("floors file");
        let floors = parse(&text).expect("floors parse");
        for floor in floors.iter().filter(|floor| floor.path.contains('/')) {
            let name = floor.path.trim_start_matches('/').split('/').next();
            assert!(
                name.is_some_and(|name| CRATES.contains(&name)),
                "{} names a crate `make coverage-floors` does not measure",
                floor.name
            );
        }
    }
}
