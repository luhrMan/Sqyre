//! The changelog (`CHANGELOG.md`, `settings-preferences.md` Updates): what
//! each version brings, for the version that runs and for a newer one.

/// The changelog this copy was built with.
pub(crate) const OWN: &str = include_str!("../../../CHANGELOG.md");

/// `(major, minor)`: patch releases add to their minor version's notes.
type Line = (u32, u32);

/// One version's notes.
#[derive(Debug, PartialEq)]
pub struct VersionNotes {
    pub version: String,
    pub groups: Vec<NoteGroup>,
}

/// Notes of one sort, such as Added.
#[derive(Debug, PartialEq)]
pub struct NoteGroup {
    pub title: String,
    pub notes: Vec<String>,
}

fn line_of(version: &str) -> Option<Line> {
    let mut parts = version.split('.');
    Some((parts.next()?.parse().ok()?, parts.next()?.parse().ok()?))
}

/// The notes in `changelog` from version `from` to version `to`, both
/// included, as written: newest first.
pub(crate) fn between(changelog: &str, from: &str, to: &str) -> Vec<VersionNotes> {
    let wanted = line_of(from).unwrap_or_default()..=line_of(to).unwrap_or_default();
    all(changelog)
        .into_iter()
        .filter(|notes| line_of(&notes.version).is_some_and(|line| wanted.contains(&line)))
        .collect()
}

fn all(changelog: &str) -> Vec<VersionNotes> {
    let mut versions: Vec<VersionNotes> = Vec::new();
    for line in changelog.lines() {
        if let Some(version) = line.strip_prefix("## ") {
            versions.push(VersionNotes {
                version: version.trim().to_string(),
                groups: Vec::new(),
            });
        } else if let Some(notes) = versions.last_mut() {
            if let Some(title) = line.strip_prefix("### ") {
                notes.groups.push(NoteGroup {
                    title: title.trim().to_string(),
                    notes: Vec::new(),
                });
            } else if let (Some(note), Some(group)) =
                (line.strip_prefix("- "), notes.groups.last_mut())
            {
                group.notes.push(note.replace('`', ""));
            }
        }
    }
    versions
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "# Changelog\n\nIntro.\n\n## 3.2\n\n### Added\n\n- Two\n\n## 3.1\n\n\
        ### Fixed\n\n- One in `db.yaml`\n\n## 3.0\n\n### Added\n\n- Zero\n";

    #[test]
    fn an_update_over_several_versions_shows_the_notes_of_each() {
        let versions = |from, to| -> Vec<String> {
            let notes = between(SAMPLE, from, to);
            notes.into_iter().map(|notes| notes.version).collect()
        };
        assert_eq!(versions("3.0.4", "3.2.1"), ["3.2", "3.1", "3.0"]);
        assert_eq!(versions("3.1.0", "3.1.6"), ["3.1"], "a patch release");
        assert_eq!(versions("3.1.0-dev", "3.1.0-dev"), ["3.1"]);
        assert_eq!(
            between(SAMPLE, "3.1.0", "3.1.0")[0].groups,
            [NoteGroup {
                title: "Fixed".to_string(),
                notes: vec!["One in db.yaml".to_string()],
            }]
        );
    }

    /// Every line is one the app, the Flatpak and the releases can show, and
    /// this version has notes: a release without them fails.
    #[test]
    fn the_changelog_has_notes_for_this_version_and_nothing_unreadable() {
        let own = between(OWN, crate::VERSION, crate::VERSION);
        assert_eq!(own.len(), 1, "one section for {}", crate::VERSION);
        assert_eq!(all(OWN)[0], own[0], "the newest version comes first");
        for notes in all(OWN) {
            assert!(line_of(&notes.version).is_some(), "## {}", notes.version);
            assert!(!notes.groups.is_empty(), "{} has no notes", notes.version);
            for group in &notes.groups {
                assert!(!group.notes.is_empty(), "### {} is empty", group.title);
            }
        }
        let start = OWN.find("\n## ").expect("a version");
        for line in OWN[start..].lines().filter(|line| !line.is_empty()) {
            assert!(
                ["## ", "### ", "- "]
                    .iter()
                    .any(|mark| line.starts_with(mark)),
                "not a heading or a one-line note: {line}"
            );
        }
    }
}
