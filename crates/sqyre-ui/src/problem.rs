//! [`Problem`]: the one report API (I3, I17). Every error and warning
//! the app or a run produces becomes a problem shown at its path.

use crate::path::Path;

/// How much a problem matters. Warnings dismiss; errors stay while
/// their cause holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Warning,
    Error,
}

/// One reported problem at one path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub severity: Severity,
    pub scope: Path,
    pub message: String,
    /// Monotonic sequence of when it was reported, for pop-once.
    pub since: u64,
}

impl Problem {
    pub fn error(scope: Path, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Error,
            scope,
            message: message.into(),
            since: 0,
        }
    }

    pub fn warning(scope: Path, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Warning,
            scope,
            message: message.into(),
            since: 0,
        }
    }
}

/// The mark shown beside whatever has problems: coloured by the worst
/// of them, its tooltip saying each one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProblemMark {
    severity: Severity,
    text: String,
}

impl ProblemMark {
    pub fn error(message: &str) -> Self {
        Self::line(Severity::Error, message)
    }

    pub fn warning(message: &str) -> Self {
        Self::line(Severity::Warning, message)
    }

    fn line(severity: Severity, message: &str) -> Self {
        let word = match severity {
            Severity::Warning => "Warning",
            Severity::Error => "Error",
        };
        Self {
            severity,
            text: format!("{word}: {message}"),
        }
    }

    /// The one mark for `problems`, errors first and each said once;
    /// none for no problems.
    pub fn of<'a>(problems: impl IntoIterator<Item = &'a Problem>) -> Option<Self> {
        Self::merged(
            problems
                .into_iter()
                .map(|p| Self::line(p.severity, &p.message)),
        )
    }

    /// The one mark for several.
    pub fn merged(marks: impl IntoIterator<Item = Self>) -> Option<Self> {
        let mut marks: Vec<Self> = marks.into_iter().collect();
        marks.sort_by_key(|mark| std::cmp::Reverse(mark.severity));
        let severity = marks.first()?.severity;
        let mut lines: Vec<String> = Vec::new();
        for mark in marks {
            if !lines.contains(&mark.text) {
                lines.push(mark.text);
            }
        }
        Some(Self {
            severity,
            text: lines.join("\n"),
        })
    }

    pub fn severity(&self) -> Severity {
        self.severity
    }

    /// What the mark says: its tooltip and its accessible name.
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// The session's problems. Appended by the app (save failures, run
/// outcomes); read by the walk for icons at a path and its ancestors.
#[derive(Clone, Debug, Default)]
pub struct Problems {
    items: Vec<Problem>,
    next_since: u64,
    /// Bumps on every change, so derived caches (tree/list problem
    /// flags) recompute only when problems actually moved.
    generation: u64,
}

impl Problems {
    pub fn new() -> Self {
        Self::default()
    }

    /// Record a problem, stamped with the next sequence number.
    pub fn report(&mut self, mut problem: Problem) {
        self.next_since += 1;
        problem.since = self.next_since;
        self.items.push(problem);
        self.generation += 1;
    }

    /// How many times the store has changed (see the field).
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The newest problem's sequence number (0 when empty): the
    /// pop-once watermark compares against it.
    pub fn newest_since(&self) -> u64 {
        self.items.iter().map(|p| p.since).max().unwrap_or(0)
    }

    pub fn error(&mut self, scope: Path, message: impl Into<String>) {
        self.report(Problem::error(scope, message));
    }

    pub fn warning(&mut self, scope: Path, message: impl Into<String>) {
        self.report(Problem::warning(scope, message));
    }

    /// Drop the warnings at `scope` (dismissed); errors stay.
    pub fn dismiss_warnings_at(&mut self, scope: &Path) {
        self.items
            .retain(|p| p.scope != *scope || p.severity == Severity::Error);
        self.generation += 1;
    }

    /// Drop every warning, wherever it sits (the status line's
    /// dismiss); errors stay while their cause holds.
    pub fn dismiss_warnings(&mut self) {
        self.items.retain(|p| p.severity == Severity::Error);
        self.generation += 1;
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.generation += 1;
    }

    /// Drop every problem reported at `scope` (its cause is fixed).
    pub fn retain_not_at(&mut self, scope: &Path) {
        self.items.retain(|p| &p.scope != scope);
        self.generation += 1;
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Problem> {
        self.items.iter()
    }

    /// Problems reported exactly at `path`.
    pub fn at<'a>(&'a self, path: &'a Path) -> impl Iterator<Item = &'a Problem> + 'a {
        self.items.iter().filter(move |p| &p.scope == path)
    }

    /// Problems reported at `path` or any ancestor of it.
    pub fn at_or_above(&self, path: &Path) -> Vec<&Problem> {
        let mut scopes = Vec::new();
        let mut at = Some(path.clone());
        while let Some(p) = at {
            scopes.push(p.clone());
            at = p.parent();
        }
        self.items
            .iter()
            .filter(|p| scopes.contains(&p.scope))
            .collect()
    }

    /// The most severe problem at or above `path`, if any.
    pub fn worst_at_or_above(&self, path: &Path) -> Option<&Problem> {
        self.at_or_above(path)
            .into_iter()
            .max_by_key(|p| (p.severity == Severity::Error, p.since))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_takes_the_worst_severity_and_says_each_problem_once() {
        assert_eq!(ProblemMark::of([]), None);
        let warning = Problem::warning(Path::root(), "careful");
        let error = Problem::error(Path::root(), "bad blur");
        let only = ProblemMark::of([&warning]).unwrap();
        assert_eq!(only, ProblemMark::warning("careful"));
        let both = ProblemMark::of([&warning, &error, &warning]).unwrap();
        assert_eq!(both.severity(), Severity::Error);
        assert_eq!(both.text(), "Error: bad blur\nWarning: careful");
    }

    #[test]
    fn problems_roll_up_to_ancestors_and_dismiss_warnings_only() {
        let mut problems = Problems::new();
        let root = Path::named("macros");
        let child = root.child(crate::path::Segment::Field("blur"));
        problems.error(child.clone(), "bad blur");
        problems.warning(root.clone(), "careful");
        assert_eq!(
            problems.worst_at_or_above(&child).unwrap().severity,
            Severity::Error
        );
        problems.dismiss_warnings_at(&root);
        assert_eq!(problems.at(&root).count(), 0);
        assert_eq!(problems.at(&child).count(), 1);
    }
}
