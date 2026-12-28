//! How a marker blinks, in the window and on the desktop.

use std::time::Duration;

/// How long a blinking marker shows, then how long it does not.
const HALF: Duration = Duration::from_millis(500);

/// The blink of one marker. It starts over, showing, when what it marks
/// changes, so one that is being moved does not go out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Blink<P> {
    marked: Option<(P, Duration)>,
}

impl<P> Default for Blink<P> {
    fn default() -> Self {
        Self { marked: None }
    }
}

impl<P: PartialEq> Blink<P> {
    /// Whether the marker of `place` shows at `now`, on any clock that only
    /// goes forward, and how long until that changes.
    pub fn at(&mut self, now: Duration, place: P) -> (bool, Duration) {
        let since = match &self.marked {
            Some((marked, since)) if *marked == place => *since,
            _ => now,
        };
        self.marked = Some((place, since));
        let gone = now.saturating_sub(since).as_nanos();
        let half = HALF.as_nanos();
        let into = Duration::from_nanos((gone % half) as u64);
        ((gone / half).is_multiple_of(2), HALF - into)
    }

    /// When the blink last started over, on the clock given to [`Self::at`].
    pub fn since(&self) -> Option<Duration> {
        self.marked.as_ref().map(|(_, since)| *since)
    }

    /// Mark `place` in step with a marker that has blinked since `since`.
    pub fn join(&mut self, place: P, since: Duration) {
        self.marked = Some((place, since));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_marker_goes_on_and_off_and_shows_while_it_moves() {
        let ms = Duration::from_millis;
        let mut blink = Blink::default();
        assert_eq!(blink.at(ms(700), 'a'), (true, ms(500)), "a new one shows");
        assert_eq!(blink.at(ms(1100), 'a'), (true, ms(100)));
        assert_eq!(blink.at(ms(1200), 'a'), (false, ms(500)));
        assert_eq!(blink.at(ms(1700), 'a'), (true, ms(500)));
        assert_eq!(blink.at(ms(2300), 'a'), (false, ms(400)));
        assert_eq!(blink.at(ms(2350), 'b'), (true, ms(500)), "moved");
    }

    #[test]
    fn a_marker_that_joins_another_goes_on_and_off_with_it() {
        let ms = Duration::from_millis;
        let (mut first, mut second) = (Blink::default(), Blink::default());
        first.at(ms(700), 'a');
        assert_eq!(second.at(ms(400), 'b'), (true, ms(500)));
        second.join('b', first.since().expect("it blinks"));
        for now in [700, 1100, 1200, 1700, 2300].map(ms) {
            assert_eq!(second.at(now, 'b'), first.at(now, 'a'), "{now:?}");
        }
    }
}
