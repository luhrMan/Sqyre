//! The run tunables: one definition and type for each (I5), stored in the
//! settings and handed to every run.

use crate::Unused;
use serde::{Deserialize, Serialize};
use std::num::NonZeroU32;

crate::wire_default!(
    /// The run's loop limit.
    pub(crate) LoopLimit: NonZeroU32 = NonZeroU32::new(100_000).unwrap()
);
crate::wire_default!(
    /// How deep Run Macro nests.
    pub(crate) RunMacroDepth: NonZeroU32 = NonZeroU32::new(32).unwrap()
);
crate::wire_default!(
    /// The longest edge of a logged image, in pixels.
    pub(crate) LogImageEdge: NonZeroU32 = NonZeroU32::new(640).unwrap()
);

/// How every macro runs: the limits and choices a run reads, none of them
/// a stand-in value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, crate::Fields)]
pub struct RunOptions {
    /// The most passes a loop or a repeating detection makes when it sets
    /// no limit of its own.
    #[serde(
        rename = "looplimit",
        default = "LoopLimit::value",
        skip_serializing_if = "LoopLimit::is"
    )]
    #[field(kind = Bounded(Bounded::LOOP_LIMIT))]
    pub loop_limit: NonZeroU32,
    /// How deep Run Macro may nest, the running macro included.
    #[serde(
        rename = "runmacrodepth",
        default = "RunMacroDepth::value",
        skip_serializing_if = "RunMacroDepth::is"
    )]
    #[field(label = "Run Macro depth", kind = Bounded(Bounded::RUN_MACRO_DEPTH))]
    pub run_macro_depth: NonZeroU32,
    /// Matches within this many pixels of each other are one match;
    /// unset for the matcher's own distance.
    #[serde(
        rename = "closematchdistance",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    #[field(kind = Bounded(Bounded::CLOSE_MATCH_DISTANCE))]
    pub close_match_distance: Option<NonZeroU32>,
    /// Stop trying an item's other images once one is found.
    #[serde(
        rename = "variantexitearly",
        default = "crate::On::value",
        skip_serializing_if = "crate::On::is"
    )]
    #[field(label = "Stop at the first image found")]
    pub variant_exit_early: bool,
    /// Release keys and buttons still held when a macro ends, however it
    /// ends.
    #[serde(
        rename = "releaseheldinputs",
        default = "crate::On::value",
        skip_serializing_if = "crate::On::is"
    )]
    pub release_held_inputs: bool,
    /// Move the cursor back to where it was before the run, however the
    /// run ends.
    #[serde(
        rename = "restorecursor",
        default,
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub restore_cursor: bool,
    /// The longest edge of an image kept in the action log, in pixels.
    #[serde(
        rename = "logimageedge",
        default = "LogImageEdge::value",
        skip_serializing_if = "LogImageEdge::is"
    )]
    #[field(label = "Log image edge", kind = Bounded(Bounded::LOG_IMAGE_EDGE))]
    pub log_image_edge: NonZeroU32,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            loop_limit: LoopLimit::value(),
            run_macro_depth: RunMacroDepth::value(),
            close_match_distance: None,
            variant_exit_early: true,
            release_held_inputs: true,
            restore_cursor: false,
            log_image_edge: LogImageEdge::value(),
        }
    }
}

impl Unused for RunOptions {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Bounded, Fields};

    /// Each default lies in its field's range.
    #[test]
    fn defaults_are_in_range() {
        let o = RunOptions::default();
        for (spec, value) in [
            (RunOptions::LOOP_LIMIT, o.loop_limit),
            (RunOptions::RUN_MACRO_DEPTH, o.run_macro_depth),
            (RunOptions::LOG_IMAGE_EDGE, o.log_image_edge),
        ] {
            let crate::FieldKind::Bounded(range) = spec.kind else {
                panic!("{} is bounded", spec.key);
            };
            assert!(range.contains(f64::from(value.get())), "{}", spec.key);
        }
        assert_eq!(RunOptions::FIELDS.len(), 7);
        assert_eq!(Bounded::LOOP_LIMIT.max, Bounded::MAX_ITERATIONS.max);
    }

    #[test]
    fn zero_is_never_read_as_a_limit() {
        for key in [
            "looplimit",
            "runmacrodepth",
            "closematchdistance",
            "logimageedge",
        ] {
            let yaml = format!("{key}: 0\n");
            assert!(
                serde_yaml::from_str::<RunOptions>(&yaml).is_err(),
                "{key}: 0 reads"
            );
        }
    }
}
