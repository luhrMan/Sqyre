//! Where the mouse was at each moment of a recording whose system reports
//! its position too seldom (Wayland): the mouse's raw motion tells the shape
//! and the time, and the positions reported now and then tell the place.

#[cfg(test)]
mod tests;

use sqyre_bridges::RecordEvent;
use std::time::{Duration, Instant};

/// How late a position may be reported and still be where the last raw
/// motion went, not a move of its own (a touch screen, another program).
const SETTLE: Duration = Duration::from_millis(250);

/// The raw motion up to one moment: the sum of it, and how far it went.
#[derive(Clone, Copy, Default)]
struct Raw {
    x: f64,
    y: f64,
    travelled: f64,
}

/// A reported position, and how many raw motions came before it.
struct Anchor {
    after: usize,
    x: f64,
    y: f64,
}

/// `events` with a position in place of each raw motion. Without raw motion
/// they are as they were.
pub(super) fn placed(events: &[RecordEvent]) -> Vec<RecordEvent> {
    let mut raw = vec![Raw::default()];
    let mut moved_at: Option<Instant> = None;
    let mut anchors: Vec<Anchor> = Vec::new();
    // Whether each reported position is a move of its own.
    let mut own = Vec::new();
    for event in events {
        match *event {
            RecordEvent::Nudge { dx, dy, at } => {
                let (dx, dy) = (f64::from(dx), f64::from(dy));
                let so_far = raw.last().copied().unwrap_or_default();
                raw.push(Raw {
                    x: so_far.x + dx,
                    y: so_far.y + dy,
                    travelled: so_far.travelled + dx.hypot(dy),
                });
                moved_at = Some(at);
            }
            RecordEvent::Move { x, y, at } => {
                let after = raw.len() - 1;
                let settles = moved_at.is_some_and(|moved| at.duration_since(moved) <= SETTLE);
                // The first is where the mouse was before it moved.
                let is_own = !settles && !anchors.is_empty();
                own.push(is_own);
                anchors.pop_if(|last| last.after == after && !is_own);
                anchors.push(Anchor {
                    after,
                    x: f64::from(x),
                    y: f64::from(y),
                });
            }
            RecordEvent::Button { .. } | RecordEvent::Key { .. } => {}
        }
    }
    if raw.len() == 1 {
        return events.to_vec();
    }
    let mut spots = spots(&raw, &anchors).into_iter();
    let mut own = own.into_iter();
    let mut now = None;
    let mut out = Vec::new();
    for event in events {
        let moved = match *event {
            RecordEvent::Nudge { at, .. } => spots.next().map(|spot| (spot, at)),
            RecordEvent::Move { x, y, at } => (own.next() == Some(true)).then_some(((x, y), at)),
            RecordEvent::Button {
                button,
                pressed,
                x,
                y,
                at,
            } => {
                let (x, y) = now.unwrap_or((x, y));
                out.push(RecordEvent::Button {
                    button,
                    pressed,
                    x,
                    y,
                    at,
                });
                None
            }
            RecordEvent::Key { .. } => {
                out.push(event.clone());
                None
            }
        };
        if let Some(((x, y), at)) = moved.filter(|(spot, _)| now != Some(*spot)) {
            now = Some((x, y));
            out.push(RecordEvent::Move { x, y, at });
        }
    }
    out
}

/// Where each raw motion went: none when no position was ever reported.
fn spots(raw: &[Raw], anchors: &[Anchor]) -> Vec<(i32, i32)> {
    let (Some(first), Some(last)) = (anchors.first(), anchors.last()) else {
        return Vec::new();
    };
    // Pixels for each count, over the whole recording.
    let (mut pixels, mut counts) = (0.0, 0.0);
    for pair in anchors.windows(2) {
        if pair[0].after == pair[1].after {
            continue;
        }
        let (from, to) = (raw[pair[0].after], raw[pair[1].after]);
        pixels += (pair[1].x - pair[0].x).hypot(pair[1].y - pair[0].y);
        counts += (to.x - from.x).hypot(to.y - from.y);
    }
    let gain = if pixels > 0.0 && counts > 0.0 {
        pixels / counts
    } else {
        1.0
    };
    let from = |anchor: &Anchor, to: Raw| {
        let base = raw[anchor.after];
        (
            anchor.x + gain * (to.x - base.x),
            anchor.y + gain * (to.y - base.y),
        )
    };
    let pixel = |(x, y): (f64, f64)| (x.round() as i32, y.round() as i32);

    let mut spots = Vec::with_capacity(raw.len());
    spots.extend(
        raw[1..=first.after]
            .iter()
            .map(|&to| pixel(from(first, to))),
    );
    for pair in anchors.windows(2) {
        let (start, end) = (&pair[0], &pair[1]);
        // What the raw motion misses the next position by is spread over
        // the way there.
        let reached = from(start, raw[end.after]);
        let missed = (end.x - reached.0, end.y - reached.1);
        let begun = raw[start.after].travelled;
        let way = raw[end.after].travelled - begun;
        spots.extend(raw[start.after + 1..=end.after].iter().map(|&to| {
            let share = if way > 0.0 {
                (to.travelled - begun) / way
            } else {
                1.0
            };
            let (x, y) = from(start, to);
            pixel((x + missed.0 * share, y + missed.1 * share))
        }));
    }
    spots.extend(
        raw[last.after + 1..]
            .iter()
            .map(|&to| pixel(from(last, to))),
    );
    spots
}
