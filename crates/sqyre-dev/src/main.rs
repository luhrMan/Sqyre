#![forbid(unsafe_code)]

//! Developer commands. The Makefile and CI run them; no other crate depends on this
//! one and nothing here ships.

mod agent_review;
mod clean_sweep;
mod coverage_floors;
mod diff_quality;
mod git;
mod lcov;
mod release_plan;
mod test_code;

use std::error::Error;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use git::Git;

const USAGE: &str = "\
usage: sqyre-dev <command>
  coverage-floors [--report <lcov file>]    check line coverage against its floors
  diff-quality [<base> [<head>]]            check a diff (default: since main, uncommitted included)
  agent-review [<base> [<head>]]            have the agent CLI review commits (default: since main)
  clean-sweep [--dry-run] <target dir>...   delete superseded builds of our crates
  release-plan [--dry-run]                  whether CI releases, and as which version";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let root = workspace_root();
    let git = Git::at(&root);
    match args.as_slice() {
        ["coverage-floors"] => exit(coverage_floors::run(&root, None)),
        ["coverage-floors", "--report", report] => {
            exit(coverage_floors::run(&root, Some(Path::new(report))))
        }
        ["diff-quality", range @ ..] if range.len() <= 2 => exit(diff_quality::run(
            &git,
            range.first().copied(),
            range.get(1).copied(),
        )),
        ["agent-review", range @ ..] if range.len() <= 2 => exit(agent_review::run(
            &git,
            range.first().copied(),
            range.get(1).copied(),
        )),
        ["clean-sweep", "--dry-run", targets @ ..] => exit(clean_sweep::run(targets, true)),
        ["clean-sweep", targets @ ..] => exit(clean_sweep::run(targets, false)),
        ["release-plan"] => exit(release_plan::run(&git, false)),
        ["release-plan", "--dry-run"] => exit(release_plan::run(&git, true)),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn workspace_root() -> PathBuf {
    let mut root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    root.pop();
    root.pop();
    root
}

/// Success when the check passed; an error is printed with its causes.
fn exit(result: Result<bool, impl Error>) -> ExitCode {
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("sqyre-dev: {error}");
            let mut cause = error.source();
            while let Some(error) = cause {
                eprintln!("  because: {error}");
                cause = error.source();
            }
            ExitCode::FAILURE
        }
    }
}
