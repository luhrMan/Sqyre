//! The Android kit: the snapshot a background overlay tap runs
//! from. One [`AndroidKit`] is built from the library and settings
//! as they stood at the last commit (or settings change); a tap
//! launches through it without touching the live app, and a new
//! commit replaces it wholesale. `generation` counts replacements
//! so a frame that changed nothing is provably rebuilding nothing.

use std::sync::Arc;

use sqyre_next_executor::RunKit;
use sqyre_next_persist::Settings;

use crate::catalog::LibraryLookup;

/// One built kit snapshot, with the settings it was built under.
#[derive(Clone)]
pub struct AndroidKit {
    kit: Arc<RunKit>,
    lookup: Arc<LibraryLookup>,
    settings: Settings,
    generation: u64,
}

impl AndroidKit {
    pub fn new(
        kit: RunKit,
        lookup: Arc<LibraryLookup>,
        settings: Settings,
        generation: u64,
    ) -> Self {
        Self {
            kit: Arc::new(kit),
            lookup,
            settings,
            generation,
        }
    }

    /// The run kit a tap launches through.
    pub fn kit(&self) -> &Arc<RunKit> {
        &self.kit
    }

    /// The library snapshot the kit was built from (its macro ids
    /// scope the problems a tap reports).
    pub fn lookup(&self) -> &Arc<LibraryLookup> {
        &self.lookup
    }

    /// The settings this kit was built under.
    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// How many kits were built before this one, plus one.
    pub fn generation(&self) -> u64 {
        self.generation
    }
}
