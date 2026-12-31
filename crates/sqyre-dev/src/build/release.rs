//! A build's version, and its notes from `CHANGELOG.md`.

use std::path::Path;

use super::BuildError;
use crate::files::read;

/// What a build calls itself: `RELEASE_VERSION` when releasing, else a `-dev`
/// version, which never updates itself.
pub(super) fn build_version() -> String {
    match crate::env::var("RELEASE_VERSION") {
        Some(version) if !version.is_empty() => version,
        _ => concat!(env!("CARGO_PKG_VERSION"), "-dev").to_owned(),
    }
}

/// `release-notes`: prints the notes for `version`.
pub(crate) fn print_notes(root: &Path, version: &str) -> Result<(), BuildError> {
    println!("{}", notes(root, version)?);
    Ok(())
}

/// `CHANGELOG.md`'s section for `version`'s MAJOR.MINOR, without its heading.
pub(super) fn notes(root: &Path, version: &str) -> Result<String, BuildError> {
    let version = version.trim_end_matches("-dev");
    let line = version.rsplit_once('.').map_or(version, |(line, _)| line);
    section(&read(&root.join("CHANGELOG.md"))?, line)
        .ok_or_else(|| BuildError::NoNotes(line.to_owned()))
}

fn section(changelog: &str, line: &str) -> Option<String> {
    let heading = format!("## {line}");
    let body: Vec<&str> = changelog
        .lines()
        .skip_while(|text| *text != heading)
        .skip(1)
        .take_while(|text| !text.starts_with("## "))
        .collect();
    let body = body.join("\n").trim().to_owned();
    (!body.is_empty()).then_some(body)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHANGELOG: &str =
        "# Changes\n\n## 3.1\n\n- New\n\n### Fixed\n- Old\n\n## 3.0\n\n## 2.0\n- Two\n";

    #[test]
    fn a_section_ends_at_the_next_version() {
        assert_eq!(
            section(CHANGELOG, "3.1").as_deref(),
            Some("- New\n\n### Fixed\n- Old")
        );
        assert_eq!(section(CHANGELOG, "2.0").as_deref(), Some("- Two"));
    }

    #[test]
    fn a_version_without_notes_has_no_section() {
        assert_eq!(section(CHANGELOG, "3.0"), None);
        assert_eq!(section(CHANGELOG, "3"), None);
    }
}
