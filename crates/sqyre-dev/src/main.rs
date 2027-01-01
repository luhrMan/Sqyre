#![forbid(unsafe_code)]

//! Developer commands. The Makefile and CI run them; no other crate depends on this
//! one and nothing here ships.

mod agent_review;
mod agent_tokens;
mod build;
mod clean_sweep;
mod coverage_floors;
mod diff_quality;
mod env;
mod files;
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
  coverage-clean                            clear the last coverage run, keeping built libraries
  diff-quality [<base> [<head>]]            check a diff (default: since main, uncommitted included)
  agent-review [<base> [<head>]]            have the agent CLI review commits (default: since main)
  agent-tokens <projects dir>               tokens each .claude/agents agent has used
  clean-sweep [--dry-run] <target dir>...   delete superseded builds of our crates
  queued <program> [<args>...]              run it when no other checkout runs a queued one
  release-plan [--dry-run]                  whether CI releases, and as which version
  release-notes <version>                   print a version's notes from CHANGELOG.md
  ocr-models                                download the OCR models that are missing
  bundle <profile> <name>                   a portable Linux directory, bin/<name>/
  appimage                                  package target/dist/sqyre as an AppImage
  flatpak                                   build and package the Flatpak
  windows                                   build bin/sqyre.exe
  windows-smoke <sqyre.exe> <probe.exe>     run built exes on a Windows desktop
  install-desktop                           launcher entry and icon for bin/sqyre
  android | android-check | android-image   the APK, a compile check, the SDK image
  emulator start [--headless] | view | install | screenshot [<file>] | adb <args>... | stop";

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
        ["coverage-clean"] => done(coverage_floors::clean(&root)),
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
        ["agent-tokens", projects] => exit(agent_tokens::run(
            &root,
            Path::new(projects),
            &build::host_path(&root),
        )),
        ["clean-sweep", "--dry-run", targets @ ..] => exit(clean_sweep::run(targets, true)),
        ["clean-sweep", targets @ ..] => exit(clean_sweep::run(targets, false)),
        ["queued", program, args @ ..] => done(build::queue::run(&root, program, args)),
        ["release-plan"] => exit(release_plan::run(&git, false)),
        ["release-plan", "--dry-run"] => exit(release_plan::run(&git, true)),
        ["release-notes", version] => done(build::print_notes(&root, version)),
        ["ocr-models"] => done(build::ocr_models::ensure(&root)),
        ["bundle", profile, name] => done(build::bundle::run(&root, profile, name)),
        ["appimage"] => done(build::appimage::run(&root)),
        ["flatpak"] => done(build::flatpak::run(&root)),
        ["windows"] => done(build::windows::run(&root)),
        ["windows-smoke", exe, probe] => done(build::smoke::run(Path::new(exe), Path::new(probe))),
        ["install-desktop"] => done(build::desktop_entry::install(&root)),
        ["android"] => done(build::android::apk(&root)),
        ["android-check"] => done(build::android::check(&root)),
        ["android-image"] => done(build::android::image(&root)),
        ["emulator", "start"] => done(build::emulator::start(&root, false)),
        ["emulator", "start", "--headless"] => done(build::emulator::start(&root, true)),
        ["emulator", "view"] => done(build::emulator::view(&root)),
        ["emulator", "install"] => done(build::emulator::install(&root)),
        ["emulator", "screenshot"] => done(build::emulator::screenshot(&root, None)),
        ["emulator", "screenshot", file] => done(build::emulator::screenshot(&root, Some(file))),
        ["emulator", "adb", args @ ..] => done(build::emulator::adb(args)),
        ["emulator", "stop"] => done(build::emulator::stop()),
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

/// For a command that either works or fails, with no verdict of its own.
fn done(result: Result<(), impl Error>) -> ExitCode {
    exit(result.map(|()| true))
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
