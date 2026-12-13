//! The OS hooks feeding the new tree's one router, over `sqyre-hotkeys`'
//! tap (`structure/plans/next-run.md` decision 5).

use crate::map;
use parking_lot::Mutex;
use sqyre_next_bridges::{Bridges, Fired, Router};
use std::sync::Arc;

/// Why the OS hooks did not start, or stopped on their own.
#[derive(Debug, thiserror::Error)]
pub enum HooksError {
    #[error("cannot start the global key hooks")]
    Start(#[source] sqyre_hotkeys::TapError),
    #[error("the global key hooks stopped")]
    Ended(#[source] sqyre_hotkeys::TapError),
}

/// The running OS hooks; dropping it stops them.
pub struct OsHooks {
    _tap: sqyre_hotkeys::TapHandle,
}

/// Where a hook event goes: the router, then whoever acts on what fired.
struct Feed {
    router: Mutex<Router>,
    on_fired: Arc<dyn Fn(Fired) + Send + Sync>,
}

impl OsHooks {
    /// Route the OS hooks' events over `bridges`. `on_fired` gets each
    /// key's stop and macro chords; `on_end`, why the watch ended early.
    pub fn start(
        bridges: Bridges,
        on_fired: Arc<dyn Fn(Fired) + Send + Sync>,
        on_end: Arc<dyn Fn(HooksError) + Send + Sync>,
    ) -> Result<Self, HooksError> {
        let moves = bridges.clone();
        let feed = Arc::new(Feed {
            router: Mutex::new(Router::new(bridges)),
            on_fired,
        });
        let tap = sqyre_hotkeys::HookTap {
            on_event: Arc::new(move |event| deliver(&feed, event)),
            wants_moves: Arc::new(move || moves.wants_moves()),
            on_end: Arc::new(move |e| on_end(HooksError::Ended(e))),
        };
        let tap = sqyre_hotkeys::OsHotkeys::tap(tap).map_err(HooksError::Start)?;
        Ok(Self { _tap: tap })
    }
}

/// Route one hook event, then run what it fired with the router released.
fn deliver(feed: &Feed, event: sqyre_hotkeys::HookEvent) {
    let effects = feed.router.lock().route(map::hook_event(event));
    let fired = effects.run();
    if fired != Fired::default() {
        (feed.on_fired)(fired);
    }
}

#[cfg(test)]
mod tests;
