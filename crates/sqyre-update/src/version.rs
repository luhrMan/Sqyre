//! Parse and compare Sqyre versions (`MAJOR.MINOR.PATCH`, tagged `vMAJOR.MINOR.PATCH`).

/// `(major, minor, patch)`.
pub type VersionParts = (u32, u32, u32);

/// Releases before 3.0 are tagged with their date, which is not a version: `2026`
/// would otherwise be the newest major.
const FIRST_YEAR: u32 = 2000;

/// A build that is not a release: `3.0.0-dev`.
pub fn is_dev_build(version: &str) -> bool {
    version.ends_with("-dev")
}

pub fn strip_v(tag: &str) -> &str {
    tag.strip_prefix('v')
        .or_else(|| tag.strip_prefix('V'))
        .unwrap_or(tag)
}

/// Parse `MAJOR.MINOR.PATCH` (optional leading `v`).
pub fn parse_release_version(tag: &str) -> Option<VersionParts> {
    let mut parts = strip_v(tag).split('.').map(|part| part.parse().ok());
    let version = (parts.next()??, parts.next()??, parts.next()??);
    (parts.next().is_none() && version.0 < FIRST_YEAR).then_some(version)
}

/// True when `remote` is strictly newer than `current`.
pub fn version_newer(remote: &VersionParts, current: &VersionParts) -> bool {
    remote > current
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_three_numbers_are_a_version() {
        assert_eq!(parse_release_version("v3.0.0"), Some((3, 0, 0)));
        assert_eq!(parse_release_version("3.12.4"), Some((3, 12, 4)));
        for not_a_version in ["3.0.0-dev", "v3.1", "3.0.0.1", "3..0", ""] {
            assert_eq!(
                parse_release_version(not_a_version),
                None,
                "{not_a_version}"
            );
        }
    }

    #[test]
    fn versions_compare_number_by_number_and_dates_are_never_newer() {
        let version = |tag| parse_release_version(tag).expect(tag);
        assert!(version_newer(&version("v3.0.1"), &version("3.0.0")));
        assert!(version_newer(&version("v3.10.0"), &version("3.9.2")));
        assert!(version_newer(&version("v4.0.0"), &version("3.10.7")));
        assert!(!version_newer(&version("v3.0.0"), &version("3.0.0")));
        assert!(!version_newer(&version("v3.0.9"), &version("3.1.0")));
        for dated in ["v2026.11.26", "v2026.07.28.2359"] {
            assert_eq!(parse_release_version(dated), None, "{dated}");
        }
    }

    #[test]
    fn detects_dev_builds() {
        assert!(is_dev_build("3.0.0-dev"));
        assert!(!is_dev_build("3.0.0"));
    }
}
