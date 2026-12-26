//! `release-plan`: whether CI's daily or manual run makes a release, and the
//! version it gets. MAJOR and MINOR come from the root `Cargo.toml`; PATCH is
//! the next number no tag has, so a release needs no version commit.

use std::fmt;

use sqyre_update::{parse_release_version, VersionParts};

use crate::git::{Git, GitError};

/// The workspace's one version, which this crate shares.
const CURRENT: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, thiserror::Error)]
pub(crate) enum PlanError {
    #[error(transparent)]
    Git(#[from] GitError),
    #[error("Cargo.toml's version {CURRENT} is not MAJOR.MINOR.PATCH")]
    BadVersion,
    #[error("Cargo.toml says {}, but {} is already released", dotted(.current), dotted(.released))]
    Behind {
        current: VersionParts,
        released: VersionParts,
    },
}

fn dotted((major, minor, patch): &VersionParts) -> String {
    format!("{major}.{minor}.{patch}")
}

#[derive(Debug, PartialEq, Eq)]
enum Plan {
    /// Nothing changed that a user would get.
    Skip,
    /// Build every release artifact, and publish them unless this is a dry run.
    Build {
        version: VersionParts,
        publish: bool,
    },
}

/// The outputs of CI's `gate` job.
impl fmt::Display for Plan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (build, publish, version) = match self {
            Plan::Skip => (false, false, String::new()),
            Plan::Build { version, publish } => (true, *publish, dotted(version)),
        };
        write!(
            f,
            "should_release={build}\npublish={publish}\nversion={version}"
        )
    }
}

/// Prints the plan as `key=value` lines, and why on stderr.
pub(crate) fn run(git: &Git, dry_run: bool) -> Result<bool, PlanError> {
    let current = parse_release_version(CURRENT).ok_or(PlanError::BadVersion)?;
    println!("{}", plan(git, current, dry_run)?);
    Ok(true)
}

fn plan(git: &Git, current: VersionParts, dry_run: bool) -> Result<Plan, PlanError> {
    let tags = git.text(&["tag", "--list", "v*"])?;
    let releases: Vec<(VersionParts, &str)> = tags
        .lines()
        .filter_map(|tag| Some((parse_release_version(tag)?, tag)))
        .collect();
    let changed = match releases.iter().max() {
        None => {
            eprintln!("No prior release tag; releasing HEAD.");
            true
        }
        Some((_, latest)) => {
            let changes = releasable_changes(git, latest)?;
            if changes.is_empty() {
                eprintln!("No releasable changes since {latest}.");
            } else {
                eprintln!("Releasable changes since {latest}:\n{}", changes.join("\n"));
            }
            !changes.is_empty()
        }
    };
    if dry_run {
        eprintln!("Dry run: building release artifacts without publishing.");
    } else if !changed {
        return Ok(Plan::Skip);
    }
    let version = next_version(current, releases.iter().map(|(version, _)| *version))?;
    Ok(Plan::Build {
        version,
        publish: !dry_run,
    })
}

/// The files changed since `tag` that a release would carry: all but the docs.
fn releasable_changes(git: &Git, tag: &str) -> Result<Vec<String>, GitError> {
    // Without renames, a source file moved into docs/ still counts.
    let range = format!("{tag}..HEAD");
    let mut files = git.entries(&["diff", "-z", "--name-only", "--no-renames", &range])?;
    files.retain(|file| !file.starts_with("docs/") && !file.ends_with(".md"));
    Ok(files)
}

/// `current`, or the first patch after the ones its MAJOR.MINOR already has.
fn next_version(
    current: VersionParts,
    releases: impl Iterator<Item = VersionParts>,
) -> Result<VersionParts, PlanError> {
    let (major, minor, patch) = current;
    match releases.max() {
        Some(released) if (released.0, released.1) > (major, minor) => {
            Err(PlanError::Behind { current, released })
        }
        Some(released) if (released.0, released.1) == (major, minor) => {
            Ok((major, minor, patch.max(released.2 + 1)))
        }
        Some(_) | None => Ok(current),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::TestRepo;

    fn next(current: VersionParts, releases: &[VersionParts]) -> Option<VersionParts> {
        next_version(current, releases.iter().copied()).ok()
    }

    #[test]
    fn a_patch_release_takes_the_next_free_number() {
        assert_eq!(next((3, 1, 0), &[]), Some((3, 1, 0)));
        assert_eq!(next((3, 1, 0), &[(3, 1, 0)]), Some((3, 1, 1)));
        assert_eq!(
            next((3, 1, 0), &[(3, 1, 9), (3, 1, 10), (3, 0, 40)]),
            Some((3, 1, 11))
        );
        assert_eq!(next((3, 1, 5), &[(3, 1, 2)]), Some((3, 1, 5)));
    }

    #[test]
    fn a_raised_part_starts_its_own_numbers() {
        assert_eq!(next((3, 2, 0), &[(3, 1, 7)]), Some((3, 2, 0)));
        assert_eq!(next((4, 0, 0), &[(3, 10, 2)]), Some((4, 0, 0)));
    }

    #[test]
    fn a_version_behind_a_release_is_an_error() {
        assert_eq!(next((3, 9, 0), &[(3, 10, 0)]), None);
        let error = next_version((3, 1, 0), [(4, 0, 2)].into_iter()).expect_err("behind");
        assert_eq!(
            error.to_string(),
            "Cargo.toml says 3.1.0, but 4.0.2 is already released"
        );
    }

    fn tag(repo: &TestRepo, name: &str) {
        repo.git.bytes(&["tag", name]).expect("git tag");
    }

    fn planned(repo: &TestRepo, dry_run: bool) -> Plan {
        plan(&repo.git, (3, 0, 0), dry_run).expect("plan")
    }

    fn build(version: VersionParts, publish: bool) -> Plan {
        Plan::Build { version, publish }
    }

    #[test]
    fn the_first_release_ignores_date_tags() {
        let repo = TestRepo::new();
        repo.write("a.rs", "");
        repo.commit("one");
        tag(&repo, "v2026.11.26");
        assert_eq!(planned(&repo, false), build((3, 0, 0), true));
    }

    #[test]
    fn only_changes_users_get_make_a_release() {
        let repo = TestRepo::new();
        repo.write("a.rs", "one\n");
        repo.commit("one");
        tag(&repo, "v3.0.0");
        assert_eq!(planned(&repo, false), Plan::Skip);
        repo.write("docs/a.png", "x");
        repo.write("README.md", "x");
        repo.commit("docs");
        assert_eq!(planned(&repo, false), Plan::Skip);
        repo.write("a.rs", "two\n");
        repo.commit("two");
        assert_eq!(planned(&repo, false), build((3, 0, 1), true));
    }

    #[test]
    fn changes_are_counted_from_the_highest_version() {
        let repo = TestRepo::new();
        repo.write("a.rs", "one\n");
        repo.commit("one");
        tag(&repo, "v3.0.9");
        repo.write("a.rs", "two\n");
        repo.commit("two");
        tag(&repo, "v3.0.10");
        assert_eq!(planned(&repo, false), Plan::Skip);
    }

    #[test]
    fn a_dry_run_builds_whatever_changed_and_never_publishes() {
        let repo = TestRepo::new();
        repo.write("a.rs", "one\n");
        repo.commit("one");
        tag(&repo, "v3.0.0");
        assert_eq!(planned(&repo, true), build((3, 0, 1), false));
    }

    #[test]
    fn a_plan_prints_ci_outputs() {
        assert_eq!(
            build((3, 0, 1), true).to_string(),
            "should_release=true\npublish=true\nversion=3.0.1"
        );
        assert_eq!(
            Plan::Skip.to_string(),
            "should_release=false\npublish=false\nversion="
        );
    }
}
