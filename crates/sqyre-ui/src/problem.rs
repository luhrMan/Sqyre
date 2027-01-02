//! [`Problem`]: the one report API (I3, I17). Every error and warning
//! the app or a run produces becomes a problem shown at its path.

use std::time::{Duration, Instant};

use crate::path::Path;

/// How long a passing warning shows.
pub const PASSING_FOR: Duration = Duration::from_secs(10);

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
    /// When it goes by itself: what it says was over at once, so there is
    /// nothing to fix. `None` while it has a cause that lasts.
    pub until: Option<Instant>,
    /// Where it is fixed, when that is not where it is: its mark goes there.
    pub fix: Option<Path>,
}

impl Problem {
    pub fn error(scope: Path, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Error,
            scope,
            message: message.into(),
            since: 0,
            until: None,
            fix: None,
        }
    }

    pub fn warning(scope: Path, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Warning,
            ..Self::error(scope, message)
        }
    }

    /// This problem, which is fixed at `place`.
    pub fn fixed_at(mut self, place: Path) -> Self {
        self.fix = Some(place);
        self
    }
}

/// The mark shown beside whatever has problems: coloured by the worst
/// of them, its tooltip saying each one, a click going to the problem
/// it stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProblemMark {
    severity: Severity,
    text: String,
    /// The problem a click goes to: the worst, then the newest.
    target: Path,
    since: u64,
}

impl ProblemMark {
    pub fn error(target: Path, message: &str) -> Self {
        Self::line(Severity::Error, target, 0, message)
    }

    pub fn warning(target: Path, message: &str) -> Self {
        Self::line(Severity::Warning, target, 0, message)
    }

    fn line(severity: Severity, target: Path, since: u64, message: &str) -> Self {
        let word = match severity {
            Severity::Warning => "Warning",
            Severity::Error => "Error",
        };
        Self {
            severity,
            text: format!("{word}: {message}"),
            target,
            since,
        }
    }

    /// The one mark for `problems`, errors first and each said once;
    /// none for no problems. A click goes to the worst, then the newest.
    pub fn of<'a>(problems: impl IntoIterator<Item = &'a Problem>) -> Option<Self> {
        Self::merged(problems.into_iter().map(|p| {
            let target = p.fix.as_ref().unwrap_or(&p.scope).clone();
            Self::line(p.severity, target, p.since, &p.message)
        }))
    }

    /// The one mark for several, the worst first.
    pub fn merged(marks: impl IntoIterator<Item = Self>) -> Option<Self> {
        let mut marks: Vec<Self> = marks.into_iter().collect();
        marks.sort_by_key(|mark| {
            (
                std::cmp::Reverse(mark.severity),
                std::cmp::Reverse(mark.since),
            )
        });
        let first = marks.first()?;
        let severity = first.severity;
        let target = first.target.clone();
        let since = first.since;
        let mut lines: Vec<String> = Vec::new();
        for mark in marks {
            if !lines.contains(&mark.text) {
                lines.push(mark.text);
            }
        }
        Some(Self {
            severity,
            text: lines.join("\n"),
            target,
            since,
        })
    }

    pub fn severity(&self) -> Severity {
        self.severity
    }

    /// What the mark says: its tooltip and its accessible name.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// The number its newest worst problem was reported as.
    pub(crate) fn since(&self) -> u64 {
        self.since
    }

    /// The problem a click on this mark goes to.
    pub fn target(&self) -> &Path {
        &self.target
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
    /// Returns that number.
    pub fn report(&mut self, mut problem: Problem) -> u64 {
        self.next_since += 1;
        problem.since = self.next_since;
        self.items.push(problem);
        self.generation += 1;
        self.next_since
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

    /// Warn of what was refused or failed at `now` and left nothing to
    /// fix. It goes by itself; said again, it starts over.
    pub fn passing(&mut self, scope: Path, message: impl Into<String>, now: Instant) {
        let mut problem = Problem::warning(scope, message);
        problem.until = Some(now + PASSING_FOR);
        self.items.retain(|p| {
            p.until.is_none() || p.scope != problem.scope || p.message != problem.message
        });
        self.report(problem);
    }

    /// Drop the passing warnings whose time is over at `now`. How long the
    /// next one still has.
    pub fn drop_passed(&mut self, now: Instant) -> Option<Duration> {
        let before = self.items.len();
        self.items
            .retain(|p| p.until.is_none_or(|until| until > now));
        if self.items.len() != before {
            self.generation += 1;
        }
        let next = self.items.iter().filter_map(|p| p.until).min()?;
        Some(next.duration_since(now))
    }

    /// Drop every problem that is fixed at `place`, which was done.
    pub fn drop_fixed_at(&mut self, place: &Path) {
        self.items.retain(|p| p.fix.as_ref() != Some(place));
        self.generation += 1;
    }

    /// Drop the problem reported as number `since`, if it is still there.
    pub fn drop_reported(&mut self, since: u64) {
        self.items.retain(|p| p.since != since);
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mark_takes_the_worst_severity_and_says_each_problem_once() {
        assert_eq!(ProblemMark::of([]), None);
        let warning = Problem::warning(Path::root(), "careful");
        let error = Problem::error(Path::named("blur"), "bad blur");
        let only = ProblemMark::of([&warning]).unwrap();
        assert_eq!(only, ProblemMark::warning(Path::root(), "careful"));
        let both = ProblemMark::of([&warning, &error, &warning]).unwrap();
        assert_eq!(both.severity(), Severity::Error);
        assert_eq!(both.text(), "Error: bad blur\nWarning: careful");
        assert_eq!(both.target(), &Path::named("blur"));
    }

    #[test]
    fn a_mark_goes_where_its_problem_is_fixed() {
        let place = Path::named("settings");
        let problem = Problem::error(Path::named("read"), "not installed").fixed_at(place.clone());
        assert_eq!(ProblemMark::of([&problem]).unwrap().target(), &place);
        let mut problems = Problems::new();
        problems.report(problem);
        problems.error(Path::named("read"), "something else");
        problems.drop_fixed_at(&place);
        assert_eq!(problems.iter().count(), 1);
    }

    #[test]
    fn dismissing_warnings_keeps_the_errors() {
        let mut problems = Problems::new();
        let root = Path::named("macros");
        let child = root.child(crate::path::Segment::Field("blur"));
        problems.error(child.clone(), "bad blur");
        problems.warning(root.clone(), "careful");
        problems.dismiss_warnings();
        assert_eq!(problems.at(&root).count(), 0);
        assert_eq!(problems.at(&child).count(), 1);
    }

    /// A passing warning goes when its time is over, once however often it
    /// was said, and leaves the warnings that last.
    #[test]
    fn a_passing_warning_goes_by_itself() {
        let now = Instant::now();
        let mut problems = Problems::new();
        problems.warning(Path::root(), "lasting");
        problems.passing(Path::root(), "refused", now);
        problems.passing(Path::root(), "refused", now + PASSING_FOR / 2);
        assert_eq!(problems.iter().count(), 2, "said once");
        let left = problems.drop_passed(now + PASSING_FOR);
        assert_eq!(left, Some(PASSING_FOR / 2), "saying it again starts over");
        let generation = problems.generation();
        assert_eq!(problems.drop_passed(now + PASSING_FOR * 2), None);
        assert_ne!(problems.generation(), generation);
        let messages: Vec<_> = problems.iter().map(|p| p.message.as_str()).collect();
        assert_eq!(messages, ["lasting"]);
    }
}
