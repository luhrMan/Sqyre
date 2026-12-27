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
}
