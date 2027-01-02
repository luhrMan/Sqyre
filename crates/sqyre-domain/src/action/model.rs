//! Action identity, enums, payloads, [`Action`], and [`ActionKind`].
//!
//! Leaf module so tree/fields import types here instead of through `action/mod.rs`.

#[path = "blank.rs"]
mod blank;
#[path = "children.rs"]
mod children;
#[path = "display.rs"]
mod display;
#[path = "wire_keys.rs"]
mod wire_keys;

pub use wire_keys::ActionType;

use super::fields::{FieldId, Unused};
pub use crate::match_method::MatchMethod;
use crate::{
    kind, ColorSource, CoordRef, Count, EntityId, EntityName, Key, Millis, Percent, ScalarValue,
    Seconds, TagFilter, TagName,
};
use serde::{Deserialize, Serialize};
use std::num::NonZeroU32;

use super::press::Press;
#[cfg(test)]
use super::press::PressInput;

/// Declares a C-like string enum with `ALL`, `as_str`, `try_parse`, `Display`, and serde.
///
/// The first literal for each variant is the canonical wire string. Additional
/// `| "alias"` literals are accepted by `try_parse` only. Parsing is case-insensitive
/// after trim; an unknown value is `None` from `try_parse` and an error from serde.
/// An enum with a default declares `#[derive(Default)]` and marks one variant `#[default]`.
/// When every variant ends in `=> "Label"`, the enum also gets `label()`, the
/// name the UI shows.
#[macro_export]
macro_rules! string_enum {
    (
        $(#[$enum_meta:meta])*
        $vis:vis enum $Name:ident {
            $(
                $(#[$variant_meta:meta])*
                $Variant:ident = $first:literal $(| $rest:literal)* => $label:literal
            ),+ $(,)?
        }
    ) => {
        $crate::string_enum! {
            $(#[$enum_meta])*
            $vis enum $Name {
                $(
                    $(#[$variant_meta])*
                    $Variant = $first $(| $rest)*
                ),+
            }
        }

        impl $Name {
            /// The name the UI shows.
            pub const fn label(self) -> &'static str {
                match self {
                    $(Self::$Variant => $label,)+
                }
            }

            /// Each of [`Self::ALL`] as a choice the UI lists: its wire
            /// string and label, in the same order.
            pub const CHOICES: &'static [$crate::Choice] =
                &[$($crate::Choice { wire: $first, label: $label },)+];
        }
    };
    (
        $(#[$enum_meta:meta])*
        $vis:vis enum $Name:ident {
            $(
                $(#[$variant_meta:meta])*
                $Variant:ident = $first:literal $(| $rest:literal)*
            ),+ $(,)?
        }
    ) => {
        $(#[$enum_meta])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        $vis enum $Name {
            $(
                $(#[$variant_meta])*
                $Variant,
            )+
        }

        impl $Name {
            pub const ALL: &'static [Self] = &[$(Self::$Variant,)+];

            /// Wire strings of [`Self::ALL`], in the same order.
            pub const KEYS: &'static [&'static str] = &[$($first,)+];

            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$Variant => $first,)+
                }
            }

            pub fn try_parse(s: &str) -> Option<Self> {
                match s.trim().to_ascii_lowercase().as_str() {
                    $($first $(| $rest)* => Some(Self::$Variant),)+
                    _ => None,
                }
            }

        }

        impl std::fmt::Display for $Name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl serde::Serialize for $Name {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }

        impl<'de> serde::Deserialize<'de> for $Name {
            fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let s = <String as serde::Deserialize>::deserialize(deserializer)?;
                Self::try_parse(&s).ok_or_else(|| {
                    serde::de::Error::custom(format!(
                        "unknown {} {:?}; expected one of: {}",
                        stringify!($Name),
                        s.trim(),
                        Self::ALL
                            .iter()
                            .map(|v| v.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ))
                })
            }
        }
    };
}

pub const DEFAULT_SMOOTH_LOW: f64 = 0.05;
pub const DEFAULT_SMOOTH_HIGH: f64 = 0.20;
pub const DEFAULT_SMOOTH_DELAY_MS: i32 = 1;

/// Pause seeded into a new Wait action, and the value used when YAML omits `time`.
pub const DEFAULT_WAIT_TIME_MS: i64 = 1000;

/// Percent of the search crop used for Image Search / Match Check (`100` = full res).
pub const DEFAULT_MATCH_SCALE_PERCENT: i32 = 100;

crate::string_enum! {
    /// How condition clauses are combined.
    #[derive(Default)]
    pub enum MatchMode {
        #[default]
        All = "all" => "All clauses",
        Any = "any" => "Any clause",
    }
}

crate::string_enum! {
    /// Wait either sleeps for [`Wait::time`] or blocks on a continue chord.
    #[derive(Default)]
    pub enum WaitMode {
        #[default]
        Timed = "timed" => "Timed",
        ContinueKey = "continuekey" => "Continue key",
    }
}

crate::string_enum! {
    /// Image-search / OCR / find-pixel wait and repeat modes.
    ///
    /// Wait modes poll silently, then run the branch once. Repeat modes run the
    /// branch each iteration until the stop condition.
    #[derive(Default)]
    pub enum RepeatMode {
        #[default]
        Once = "once" => "Once",
        WaitUntilFound = "waituntilfound" => "Until appears",
        WaitWhileFound = "waitwhilefound" => "Until disappears",
        RepeatUntilFound = "repeatuntilfound" => "Repeat until found",
        RepeatWhileFound = "repeatwhilefound" => "Repeat while found",
    }
}

crate::string_enum! {
    /// A physical mouse button: what a click presses, navigate-select uses and
    /// the recorder sees.
    #[derive(Default, Hash, PartialOrd, Ord)]
    pub enum MouseButton {
        #[default]
        Left = "left" => "Left",
        Right = "right" => "Right",
        Middle = "middle" => "Middle",
        Mouse4 = "mouse4" => "Mouse 4",
        Mouse5 = "mouse5" => "Mouse 5",
    }
}

impl MouseButton {
    /// The key this side button is, when it is one.
    pub fn as_key(self) -> Option<crate::Key> {
        crate::Key::ALL
            .iter()
            .copied()
            .find(|&key| key.mouse_button() == Some(self))
    }
}

crate::string_enum! {
    /// Which way a Scroll action turns the wheel.
    #[derive(Default)]
    pub enum ScrollDirection {
        Up = "up" => "Up",
        #[default]
        Down = "down" => "Down",
    }
}

crate::string_enum! {
    /// Exit the enclosing loop, or skip to its next iteration.
    #[derive(Default)]
    pub enum LoopJumpMode {
        #[default]
        Break = "break" => "Break",
        Continue = "continue" => "Continue",
    }
}

crate::string_enum! {
    /// A press's phase: down, up, or down then up.
    #[derive(Default)]
    pub enum PressState {
        Up = "up" => "Up",
        Down = "down" => "Down",
        #[default]
        Tap = "tap" => "Tap",
    }
}

impl PressState {
    pub const fn is_down(self) -> bool {
        matches!(self, Self::Down)
    }
}

crate::string_enum! {
    /// Overlay / mask geometry.
    #[derive(Default)]
    pub enum MaskShape {
        #[default]
        Rectangle = "rectangle" => "Rectangle",
        Circle = "circle" => "Circle",
    }
}

crate::string_enum! {
    /// How detection hits are banded before left/right and top/bottom order.
    #[derive(Default)]
    pub enum MatchGrouping {
        /// ±5px Y band, then horizontal order (historical default).
        #[default]
        Row = "row" => "Row",
        /// ±5px X band, then vertical order.
        Column = "column" => "Column",
        /// No banding: vertical then horizontal.
        None = "none" => "None",
    }
}

crate::string_enum! {
    /// Primary key for Image Search item order (search + Items grid).
    #[derive(Default)]
    pub enum ItemSortBy {
        /// Display name (direction from [`ItemSortThen`] name variants).
        #[default]
        Name = "name" => "Name",
        /// Grid footprint `rows × cols` (direction from footprint then-variants).
        Footprint = "footprint" => "Footprint",
        /// [`ActionKind::ImageSearch`] tag priority list.
        Tags = "tags" => "Tags",
        /// Stored `targets` list order (drag-reorderable).
        Manual = "manual" => "Manual",
    }
}

crate::string_enum! {
    /// Within-group / secondary order after [`ItemSortBy`].
    #[derive(Default)]
    pub enum ItemSortThen {
        #[default]
        NameAsc = "name_asc" => "Name A→Z",
        NameDesc = "name_desc" => "Name Z→A",
        FootprintLarge = "footprint_large" => "Larger footprint",
        FootprintSmall = "footprint_small" => "Smaller footprint",
        ListOrder = "list_order" => "List order",
    }
}

crate::string_enum! {
    /// Comparison used by a [`ConditionClause`].
    ///
    /// Strict wire decode: an unrecognized operator fails to deserialize rather than
    /// collapsing into [`Self::Equals`], so a typo cannot silently change branch logic.
    #[derive(Default)]
    pub enum ConditionOperator {
        #[default]
        Equals = "==" => "==",
        NotEquals = "!=" => "!=",
        LessThan = "<" => "<",
        LessOrEqual = "<=" => "<=",
        GreaterThan = ">" => ">",
        GreaterOrEqual = ">=" => ">=",
        Contains = "contains" => "contains",
        StartsWith = "starts with" => "starts with",
        EndsWith = "ends with" => "ends with",
        IsSet = "is set" => "is set",
        IsEmpty = "is empty" => "is empty",
    }
}

impl ConditionOperator {
    /// True when the operator only looks at the left operand (`is set`, `is empty`).
    pub const fn is_unary(self) -> bool {
        matches!(self, Self::IsSet | Self::IsEmpty)
    }

    /// True when the operator reads the *name* of the left operand rather than its value.
    pub const fn reads_variable_name(self) -> bool {
        matches!(self, Self::IsSet)
    }
}

/// One comparison of a condition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, crate::Fields)]
pub struct ConditionClause {
    /// The value compared: text, a number or a variable.
    #[serde(default)]
    #[field(needed)]
    pub left: ScalarValue,
    /// How the left side is compared with the right.
    #[serde(default)]
    pub operator: ConditionOperator,
    /// What the left side is compared with; an operator that reads only
    /// the left side leaves it unused.
    #[serde(default)]
    #[field(needed)]
    pub right: ScalarValue,
}

/// A unary operator reads only the left side.
impl Unused for ConditionClause {
    fn unused(&self, field: FieldId<Self>) -> bool {
        field == Self::RIGHT && self.operator.is_unary()
    }
}

crate::wire_default!(
    /// Flags that default on (OCR grayscale, Navigate Select wrap and cursor).
    pub(crate) On: bool = true
);
crate::wire_default!(pub(crate) ImageBlur: i32 = 5);
crate::wire_default!(pub(crate) MatchScalePercent: Percent<i32> = Percent(DEFAULT_MATCH_SCALE_PERCENT));
crate::wire_default!(pub(crate) OcrBlur: i32 = 1);
crate::wire_default!(pub(crate) Resize: f64 = 1.0);
crate::wire_default!(pub(crate) OcrText: EntityName<kind::Variable> = EntityName::<kind::Variable>::new("ocrText"));
crate::wire_default!(pub(crate) TargetColor: ColorSource = ColorSource::Rgb(crate::Rgb::WHITE));
crate::wire_default!(pub(crate) FoundX: EntityName<kind::Variable> = EntityName::<kind::Variable>::new("foundX"));
crate::wire_default!(pub(crate) FoundY: EntityName<kind::Variable> = EntityName::<kind::Variable>::new("foundY"));
crate::wire_default!(pub(crate) SmoothLow: f64 = DEFAULT_SMOOTH_LOW);
crate::wire_default!(pub(crate) SmoothHigh: f64 = DEFAULT_SMOOTH_HIGH);
crate::wire_default!(pub(crate) SmoothDelay: Millis<i32> = Millis(DEFAULT_SMOOTH_DELAY_MS));
crate::wire_default!(pub(crate) LoopCount: Option<Count> = Some(Count::Times(1)));
crate::wire_default!(pub(crate) WaitTime: Millis<ScalarValue> = Millis(ScalarValue::Int(DEFAULT_WAIT_TIME_MS)));

impl Default for ConditionClause {
    fn default() -> Self {
        Self {
            left: ScalarValue::String(String::new()),
            operator: ConditionOperator::Equals,
            right: ScalarValue::String(String::new()),
        }
    }
}

/// How long, and how often, a detection looks before it gives up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, crate::Fields)]
pub struct WaitTilFoundConfig {
    /// Look once, wait until a match is found, or repeat while one is.
    #[serde(rename = "repeatmode", default)]
    #[field(label = "Wait mode", summary = tip, section = "Wait")]
    pub repeat_mode: RepeatMode,
    /// How long to keep looking; unset for no time limit, 0 to look once.
    #[serde(
        rename = "waittilfoundseconds",
        default,
        skip_serializing_if = "crate::is_default"
    )]
    #[field(label = "Wait seconds", kind = Bounded(Bounded::WAIT_SECONDS))]
    pub wait_til_found_seconds: Seconds<Option<f64>>,
    /// The pause between looks; unset for the platform's own.
    #[serde(
        rename = "waittilfoundintervalms",
        default,
        skip_serializing_if = "crate::is_default"
    )]
    #[field(advanced, label = "Interval ms", kind = Bounded(Bounded::WAIT_INTERVAL))]
    pub wait_til_found_interval_ms: Millis<Option<NonZeroU32>>,
    /// How many times to look; unset for the run's loop limit.
    #[serde(
        rename = "maxiterations",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    #[field(advanced, kind = Bounded(Bounded::MAX_ITERATIONS))]
    pub max_iterations: Option<NonZeroU32>,
}

/// Looking once has no timing; only repeating looks count iterations.
impl Unused for WaitTilFoundConfig {
    fn unused(&self, field: FieldId<Self>) -> bool {
        if field == Self::WAIT_TIL_FOUND_SECONDS || field == Self::WAIT_TIL_FOUND_INTERVAL_MS {
            !self.uses_timing()
        } else if field == Self::MAX_ITERATIONS {
            !self.uses_max_iterations()
        } else {
            false
        }
    }
}

impl Default for WaitTilFoundConfig {
    fn default() -> Self {
        Self {
            repeat_mode: RepeatMode::Once,
            wait_til_found_seconds: Seconds(None),
            wait_til_found_interval_ms: Millis(None),
            max_iterations: None,
        }
    }
}

impl WaitTilFoundConfig {
    /// How long to keep looking: `None` for no time limit, zero to look
    /// once. A value past [`Bounded::WAIT_SECONDS`], which validate
    /// reports, is no time limit.
    pub fn time_limit(&self) -> Option<std::time::Duration> {
        self.wait_til_found_seconds
            .0
            .and_then(|s| std::time::Duration::try_from_secs_f64(s).ok())
    }

    /// Whether a wait mode looks more than once: it has no time limit, or a
    /// time limit above zero.
    fn waits(&self) -> bool {
        self.time_limit().is_none_or(|d| !d.is_zero())
    }

    /// Silent poll until found (or the time limit).
    pub fn wait_until_found_active(&self) -> bool {
        self.repeat_mode == RepeatMode::WaitUntilFound && self.waits()
    }

    /// Silent poll while found (or the time limit).
    pub fn wait_while_found_active(&self) -> bool {
        self.repeat_mode == RepeatMode::WaitWhileFound && self.waits()
    }

    /// Run the branch each pass while the target remains found.
    pub fn is_repeat_while_found(&self) -> bool {
        self.repeat_mode == RepeatMode::RepeatWhileFound
    }

    /// Run the branch each miss (when configured) until the target is found.
    pub fn is_repeat_until_found(&self) -> bool {
        self.repeat_mode == RepeatMode::RepeatUntilFound
    }

    pub fn uses_timing(&self) -> bool {
        self.repeat_mode != RepeatMode::Once
    }

    pub fn uses_max_iterations(&self) -> bool {
        self.is_repeat_while_found() || self.is_repeat_until_found()
    }

    /// The pause between looks: the action's, else `platform_default`.
    pub fn interval_ms(&self, platform_default: NonZeroU32) -> NonZeroU32 {
        self.wait_til_found_interval_ms
            .0
            .unwrap_or(platform_default)
    }

    /// The most looks a repeat makes: the action's, else `loop_limit`, the
    /// run's ([`crate::RunOptions::loop_limit`]).
    pub fn max_iterations_or(&self, loop_limit: NonZeroU32) -> NonZeroU32 {
        self.max_iterations.unwrap_or(loop_limit)
    }

    /// The shortest pause between two of its looks; none when it looks once.
    /// A wait pauses no longer than its time limit.
    pub fn look_gap(&self, platform_default: NonZeroU32) -> Option<std::time::Duration> {
        let interval =
            std::time::Duration::from_millis(self.interval_ms(platform_default).get().into());
        if self.wait_until_found_active() || self.wait_while_found_active() {
            Some(self.time_limit().map_or(interval, |l| l.min(interval)))
        } else {
            self.uses_max_iterations().then_some(interval)
        }
    }
}

/// The variables a detection writes each match's position to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, crate::Fields)]
pub struct CoordinateOutputs {
    /// The variable each match's X position is written to.
    #[serde(
        rename = "outputxvariable",
        default = "FoundX::value",
        skip_serializing_if = "FoundX::is"
    )]
    #[field(advanced, label = "Output X", output = OutputX, section = "Outputs")]
    pub output_x_variable: EntityName<kind::Variable>,
    /// The variable each match's Y position is written to.
    #[serde(
        rename = "outputyvariable",
        default = "FoundY::value",
        skip_serializing_if = "FoundY::is"
    )]
    #[field(advanced, label = "Output Y", output = OutputY)]
    pub output_y_variable: EntityName<kind::Variable>,
}

impl Unused for CoordinateOutputs {}

impl Default for CoordinateOutputs {
    fn default() -> Self {
        Self {
            output_x_variable: FoundX::value(),
            output_y_variable: FoundY::value(),
        }
    }
}

crate::string_enum! {
    /// Which way matches in one band are taken across.
    #[derive(Default)]
    pub enum HorizontalOrder {
        #[default]
        LeftToRight = "left_to_right" => "Left → Right",
        RightToLeft = "right_to_left" => "Right → Left",
    }
}

crate::string_enum! {
    /// Which way matches in one band are taken down.
    #[derive(Default)]
    pub enum VerticalOrder {
        #[default]
        TopToBottom = "top_to_bottom" => "Top → Bottom",
        BottomToTop = "bottom_to_top" => "Bottom → Top",
    }
}

/// The order a detection takes its matches in.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, crate::Fields)]
pub struct MatchOrder {
    /// Whether matches are taken in rows or in columns.
    #[serde(default, skip_serializing_if = "crate::is_default")]
    #[field(advanced, section = "Match order")]
    pub grouping: MatchGrouping,
    /// Which way matches in one band are taken across.
    #[serde(default, skip_serializing_if = "crate::is_default")]
    #[field(advanced)]
    pub horizontal: HorizontalOrder,
    /// Which way matches in one band are taken down.
    #[serde(default, skip_serializing_if = "crate::is_default")]
    #[field(advanced)]
    pub vertical: VerticalOrder,
}

impl Unused for MatchOrder {}

/// Looks for items on screen and runs its actions once per match.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, crate::Fields)]
pub struct ImageSearch {
    /// A name for this search, shown in the tree.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[field(summary = tree)]
    pub name: String,
    /// Tags of items to search for too: every item with all the included
    /// tags and none of the excluded ones, found when the search runs.
    #[serde(rename = "targettags", default, skip_serializing_if = "Vec::is_empty")]
    #[field(label = "Tags", section = "Targets")]
    pub target_tags: Vec<TagFilter>,
    /// The items searched for.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[field(label = "Items")]
    pub targets: Vec<crate::ItemRef>,
    /// How closely the screen must match an item to count.
    #[serde(default)]
    #[field(kind = Bounded(Bounded::MATCH_TOLERANCE), section = "Matching")]
    pub tolerance: f64,
    /// How much the screen and items are blurred before matching.
    #[serde(default = "ImageBlur::value", skip_serializing_if = "ImageBlur::is")]
    #[field(advanced, kind = Bounded(Bounded::BLUR))]
    pub blur: i32,
    /// How much of the search crop's resolution is used for matching.
    #[serde(
        rename = "matchscalepercent",
        default = "MatchScalePercent::value",
        skip_serializing_if = "MatchScalePercent::is"
    )]
    #[field(advanced, label = "Match scale", kind = Bounded(Bounded::MATCH_SCALE_PERCENT))]
    pub match_scale_percent: Percent<i32>,
    /// The comparison used to score a match.
    #[serde(
        rename = "matchmethod",
        default,
        skip_serializing_if = "crate::is_default"
    )]
    #[field(advanced, label = "Method")]
    pub match_method: MatchMethod,
    /// Mirror the items before matching.
    #[serde(
        rename = "planeflip",
        default,
        skip_serializing_if = "crate::is_default"
    )]
    #[field(advanced)]
    pub plane_flip: crate::PlaneFlip,
    /// The order matching items are taken in, and shown in the Items grid.
    #[serde(rename = "sortby", default, skip_serializing_if = "crate::is_default")]
    #[field(advanced, section = "Search order")]
    pub sort_by: ItemSortBy,
    /// The order within a group after Sort by; unused when sorting by hand.
    #[serde(
        rename = "sortthen",
        default,
        skip_serializing_if = "crate::is_default"
    )]
    #[field(advanced, label = "Then")]
    pub sort_then: ItemSortThen,
    /// Which tags come first when sorting by tags.
    #[serde(rename = "tagpriority", default, skip_serializing_if = "Vec::is_empty")]
    #[field(advanced)]
    pub tag_priority: Vec<TagName>,
    #[serde(flatten)]
    pub detection: DetectionBranch,
}

/// Sorting by hand has no second order; only sorting by tags reads the tag
/// priority.
impl Unused for ImageSearch {
    fn unused(&self, field: FieldId<Self>) -> bool {
        if field == Self::SORT_THEN {
            self.sort_by == ItemSortBy::Manual
        } else if field == Self::TAG_PRIORITY {
            self.sort_by != ItemSortBy::Tags
        } else {
            false
        }
    }
}

impl Default for ImageSearch {
    fn default() -> Self {
        Self {
            name: String::new(),
            targets: Vec::new(),
            target_tags: Vec::new(),
            tolerance: 0.0,
            blur: ImageBlur::value(),
            match_scale_percent: MatchScalePercent::value(),
            match_method: MatchMethod::default(),
            plane_flip: crate::PlaneFlip::default(),
            sort_by: ItemSortBy::default(),
            sort_then: ItemSortThen::default(),
            tag_priority: Vec::new(),
            detection: DetectionBranch::default(),
        }
    }
}

/// Reads text on screen and runs its actions once per match.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, crate::Fields)]
pub struct Ocr {
    /// A name for this read, shown in the tree.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[field(summary = tree)]
    pub name: String,
    /// The text looked for.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[field(summary = tree, section = "Text")]
    pub target: String,
    /// The variable the recognized text is written to.
    #[serde(
        rename = "outputvariable",
        default = "OcrText::value",
        skip_serializing_if = "OcrText::is"
    )]
    #[field(output = Output)]
    pub output_variable: EntityName<kind::Variable>,
    /// How recognized text must relate to the target.
    #[serde(
        rename = "matchmode",
        default,
        skip_serializing_if = "crate::is_default"
    )]
    #[field(label = "Match")]
    pub match_mode: crate::OcrMatchMode,
    /// Match letter-for-letter casing instead of folding to lowercase.
    #[serde(
        rename = "casesensitive",
        default,
        skip_serializing_if = "crate::is_default"
    )]
    pub case_sensitive: bool,
    /// How much the screen is blurred before reading.
    #[serde(default = "OcrBlur::value", skip_serializing_if = "OcrBlur::is")]
    #[field(advanced, kind = Bounded(Bounded::BLUR), section = "Image cleanup")]
    pub blur: i32,
    /// The brightness below which a pixel reads as dark.
    #[serde(
        rename = "minthreshold",
        default,
        skip_serializing_if = "crate::is_default"
    )]
    #[field(advanced, kind = Bounded(Bounded::OCR_THRESHOLD))]
    pub min_threshold: i32,
    /// How much the screen is scaled before reading.
    #[serde(default = "Resize::value", skip_serializing_if = "Resize::is")]
    #[field(advanced, kind = Bounded(Bounded::OCR_RESIZE))]
    pub resize: f64,
    /// Read the screen in shades of gray.
    #[serde(default = "On::value", skip_serializing_if = "On::is")]
    #[field(advanced)]
    pub grayscale: bool,
    /// Pick the dark/light cutoff from the screen itself.
    #[serde(
        rename = "thresholdotsu",
        default,
        skip_serializing_if = "crate::is_default"
    )]
    #[field(advanced, label = "Auto black/white cutoff")]
    pub threshold_otsu: bool,
    /// Swap light and dark before reading.
    #[serde(
        rename = "thresholdinvert",
        default,
        skip_serializing_if = "crate::is_default"
    )]
    #[field(advanced, label = "Invert light/dark")]
    pub threshold_invert: bool,
    #[serde(flatten)]
    pub detection: DetectionBranch,
}

impl Unused for Ocr {}

impl Default for Ocr {
    fn default() -> Self {
        Self {
            name: String::new(),
            target: String::new(),
            output_variable: OcrText::value(),
            match_mode: crate::OcrMatchMode::default(),
            case_sensitive: false,
            blur: OcrBlur::value(),
            min_threshold: 0,
            resize: Resize::value(),
            grayscale: On::value(),
            threshold_otsu: false,
            threshold_invert: false,
            detection: DetectionBranch::default(),
        }
    }
}

/// Looks for a colour on screen and runs its actions once per match.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, crate::Fields)]
pub struct FindPixel {
    /// A name for this search, shown in the tree.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[field(summary = tree)]
    pub name: String,
    /// The colour looked for.
    #[serde(
        rename = "targetcolor",
        default = "TargetColor::value",
        skip_serializing_if = "TargetColor::is"
    )]
    #[field(needed, summary = tree, section = "Color")]
    pub target_color: ColorSource,
    /// How far a pixel's colour may be from the target and still match.
    #[serde(
        rename = "colortolerance",
        default,
        skip_serializing_if = "crate::is_default"
    )]
    #[field(kind = Bounded(Bounded::COLOR_TOLERANCE))]
    pub color_tolerance: Percent<i32>,
    #[serde(flatten)]
    pub detection: DetectionBranch,
}

impl Unused for FindPixel {}

impl Default for FindPixel {
    fn default() -> Self {
        Self {
            name: String::new(),
            target_color: TargetColor::value(),
            color_tolerance: Percent(0),
            detection: DetectionBranch::default(),
        }
    }
}

/// Shared search area / wait / coords / branch fields for ImageSearch, OCR,
/// and FindPixel.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, crate::Fields)]
pub struct DetectionBranch {
    /// Where on screen the action looks.
    #[serde(rename = "searcharea", default)]
    #[field(needed, summary = tip, section = "Area")]
    pub search_area: CoordRef<kind::SearchArea>,
    #[serde(flatten)]
    pub wait: WaitTilFoundConfig,
    #[serde(flatten)]
    pub coords: CoordinateOutputs,
    #[serde(flatten)]
    pub order: MatchOrder,
    /// Children run once per match (the "then" branch).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[field(label = "Actions")]
    pub subactions: Vec<Action>,
    /// Children run when nothing matched (the "else" branch).
    #[serde(rename = "elseactions", default, skip_serializing_if = "Vec::is_empty")]
    pub else_actions: Vec<Action>,
}

impl Unused for DetectionBranch {}

/// Clauses and how they combine: an If's test, and a Loop's while it is on.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, crate::Fields)]
pub struct Condition {
    /// Whether every clause must hold, or any one.
    #[serde(rename = "match", default, skip_serializing_if = "crate::is_default")]
    #[field(label = "Match", summary = tree)]
    pub match_mode: MatchMode,
    /// The comparisons tested. Always written, even empty, so a Loop's
    /// condition reads back on.
    #[serde(default)]
    #[field(needed, summary = tip)]
    pub clauses: Vec<ConditionClause>,
}

impl Unused for Condition {}

/// A Loop's optional condition, flattened beside its other fields: on
/// exactly when `match` or `clauses` is written.
mod loop_condition {
    use super::{Condition, ConditionClause, MatchMode};
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Deserialize)]
    struct Written {
        #[serde(rename = "match")]
        match_mode: Option<MatchMode>,
        clauses: Option<Vec<ConditionClause>>,
    }

    pub fn serialize<S: Serializer>(c: &Option<Condition>, s: S) -> Result<S::Ok, S::Error> {
        c.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Condition>, D::Error> {
        let w = Written::deserialize(d)?;
        Ok(match (w.match_mode, w.clauses) {
            (None, None) => None,
            (match_mode, clauses) => Some(Condition {
                match_mode: match_mode.unwrap_or_default(),
                clauses: clauses.unwrap_or_default(),
            }),
        })
    }
}

/// One source a For Each Row reads lines from.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, crate::Fields)]
pub struct ListColumn {
    /// The lines themselves, or the file they are read from.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    /// The variable each row's line is written to.
    #[serde(
        rename = "outputvar",
        default,
        skip_serializing_if = "EntityName::<kind::Variable>::is_empty"
    )]
    #[field(output = Output)]
    pub output_var: EntityName<kind::Variable>,
    /// The source names a file to read rather than holding the lines.
    #[serde(rename = "isfile", default, skip_serializing_if = "crate::is_default")]
    pub is_file: bool,
    /// Blank lines are not rows.
    #[serde(
        rename = "skipblanklines",
        default,
        skip_serializing_if = "crate::is_default"
    )]
    pub skip_blank_lines: bool,
}

impl Unused for ListColumn {}

/// One name/value pair inside [`ActionKind::SetVariable`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, crate::Fields)]
pub struct VariableAssignment {
    /// The variable set.
    #[serde(
        rename = "variablename",
        default,
        skip_serializing_if = "EntityName::<kind::Variable>::is_empty"
    )]
    #[field(label = "Variable", output = Value, needed, summary = tree)]
    pub variable_name: EntityName<kind::Variable>,
    /// What it is set to: text, a number, or arithmetic over variables.
    #[serde(default)]
    #[field(summary = tree)]
    pub value: ScalarValue,
}

impl Unused for VariableAssignment {}

impl VariableAssignment {
    pub fn new(name: impl Into<String>, value: ScalarValue) -> Self {
        Self {
            variable_name: EntityName::<kind::Variable>::new(name),
            value,
        }
    }
}

crate::string_enum! {
    /// Catalog model (or free text) a [`PromptQuestion`] asks for at run time.
    #[derive(Default)]
    pub enum PromptQuestionKind {
        #[default]
        Text = "text" => "Text",
        Point = "point" => "Point",
        SearchArea = "searcharea" => "Search area",
        SearchAreaOnDesktop = "searchareaondesktop" => "Search area on desktop",
        Item = "item" => "Items",
        Atlas = "atlas" => "Atlas",
    }
}

/// One question inside [`ActionKind::Prompt`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, crate::Fields)]
pub struct PromptQuestion {
    /// The question the prompt shows.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    /// The variable the answer is stored in.
    // Not required on the wire: a blank Prompt seeds an empty name
    // (skip-serialized); validate still rejects it at run and edit time.
    #[serde(
        rename = "variablename",
        default,
        skip_serializing_if = "EntityName::<kind::Variable>::is_empty"
    )]
    #[field(label = "Variable", output = Output, needed, summary = tree)]
    pub variable_name: EntityName<kind::Variable>,
    /// What the answer is: free text, or a point, search area, item or
    /// atlas picked from the running program. A search area on desktop has
    /// its cells picked on the desktop itself.
    #[serde(default)]
    #[field(label = "Ask for")]
    pub kind: PromptQuestionKind,
    /// The text the answer starts with.
    #[serde(
        rename = "presettext",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    #[field(label = "Preset text")]
    pub preset_text: String,
    /// The point the answer starts with.
    #[serde(
        rename = "presetpoint",
        default,
        skip_serializing_if = "crate::is_default"
    )]
    #[field(label = "Preset point")]
    pub preset_point: CoordRef<kind::Point>,
    /// The search area the answer starts with. The prompt opens on picking
    /// its cells.
    #[serde(
        rename = "presetsearcharea",
        default,
        skip_serializing_if = "crate::is_default"
    )]
    #[field(label = "Preset search area")]
    pub preset_search_area: CoordRef<kind::SearchArea>,
    /// The items the answer starts with.
    #[serde(rename = "presetitems", default, skip_serializing_if = "Vec::is_empty")]
    #[field(label = "Preset items")]
    pub preset_items: Vec<crate::ItemRef>,
    /// The program of the atlas the answer starts with.
    #[serde(
        rename = "presetprogram",
        default,
        skip_serializing_if = "EntityName::is_empty"
    )]
    #[field(label = "Preset program")]
    pub preset_program: EntityName<kind::Program>,
    /// The atlas the answer starts with, within the program.
    #[serde(
        rename = "presetatlas",
        default,
        skip_serializing_if = "EntityName::is_empty"
    )]
    #[field(label = "Preset atlas")]
    pub preset_atlas: EntityName<kind::Atlas>,
}

impl PromptQuestion {
    /// The answer the question starts with, as an answer is written; empty
    /// without a preset.
    pub fn preset(&self) -> String {
        match self.kind {
            PromptQuestionKind::Text => self.preset_text.clone(),
            PromptQuestionKind::Point => self.preset_point.to_wire(),
            PromptQuestionKind::SearchArea | PromptQuestionKind::SearchAreaOnDesktop => {
                self.preset_search_area.to_wire()
            }
            PromptQuestionKind::Item => crate::ItemRef::write_lines(&self.preset_items),
            PromptQuestionKind::Atlas => {
                if self.preset_program.is_empty() || self.preset_atlas.is_empty() {
                    return String::new();
                }
                crate::program_ref(&self.preset_program, &self.preset_atlas)
            }
        }
    }
}

impl Unused for PromptQuestion {
    fn unused(&self, field: FieldId<Self>) -> bool {
        let used_by: &[PromptQuestionKind] = if field == Self::PRESET_TEXT {
            &[PromptQuestionKind::Text]
        } else if field == Self::PRESET_POINT {
            &[PromptQuestionKind::Point]
        } else if field == Self::PRESET_SEARCH_AREA {
            &[
                PromptQuestionKind::SearchArea,
                PromptQuestionKind::SearchAreaOnDesktop,
            ]
        } else if field == Self::PRESET_ITEMS {
            &[PromptQuestionKind::Item]
        } else if field == Self::PRESET_PROGRAM || field == Self::PRESET_ATLAS {
            &[PromptQuestionKind::Atlas]
        } else {
            return false;
        };
        !used_by.contains(&self.kind)
    }
}

/// Built-in navigation chords for [`ActionKind::NavigateSelect`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, crate::Fields)]
pub struct NavChords {
    /// The keys that move up a cell.
    #[serde(rename = "chordup", default, skip_serializing_if = "Vec::is_empty")]
    #[field(label = "Chord up", needed, section = "Chords")]
    pub up: Vec<Key>,
    /// The keys that move down a cell.
    #[serde(rename = "chorddown", default, skip_serializing_if = "Vec::is_empty")]
    #[field(label = "Chord down", needed)]
    pub down: Vec<Key>,
    /// The keys that move left a cell.
    #[serde(rename = "chordleft", default, skip_serializing_if = "Vec::is_empty")]
    #[field(label = "Chord left", needed)]
    pub left: Vec<Key>,
    /// The keys that move right a cell.
    #[serde(rename = "chordright", default, skip_serializing_if = "Vec::is_empty")]
    #[field(label = "Chord right", needed)]
    pub right: Vec<Key>,
    /// The keys that select the current cell.
    #[serde(rename = "chordselect", default, skip_serializing_if = "Vec::is_empty")]
    #[field(label = "Chord select", needed)]
    pub select: Vec<Key>,
    /// The keys that leave the navigation.
    #[serde(rename = "chordback", default, skip_serializing_if = "Vec::is_empty")]
    #[field(label = "Chord back")]
    pub back: Vec<Key>,
}

impl Unused for NavChords {}

impl NavChords {
    pub fn blank_defaults() -> Self {
        Self {
            up: vec![Key::Up],
            down: vec![Key::Down],
            left: vec![Key::Left],
            right: vec![Key::Right],
            select: vec![Key::Enter],
            back: vec![Key::Backspace],
        }
    }
}

/// Behavior flags for Navigate Select.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, crate::Fields)]
pub struct NavOptions {
    /// Moving past an edge comes back in on the other side.
    #[serde(
        rename = "wrapedges",
        default = "On::value",
        skip_serializing_if = "On::is"
    )]
    #[field(advanced, section = "Options")]
    pub wrap_edges: bool,
    /// The mouse follows the current cell.
    #[serde(
        rename = "movecursorwithnav",
        default = "On::value",
        skip_serializing_if = "On::is"
    )]
    #[field(advanced)]
    pub move_cursor_with_nav: bool,
    /// The mouse glides to each cell rather than jumping.
    #[serde(default, skip_serializing_if = "crate::is_default")]
    #[field(advanced)]
    pub smooth: bool,
    /// Holding a navigation key keeps moving.
    #[serde(
        rename = "holdrepeat",
        default,
        skip_serializing_if = "crate::is_default"
    )]
    #[field(advanced)]
    pub hold_repeat: bool,
}

impl Unused for NavOptions {}

impl Default for NavOptions {
    fn default() -> Self {
        Self {
            wrap_edges: On::value(),
            move_cursor_with_nav: On::value(),
            smooth: false,
            hold_repeat: false,
        }
    }
}

/// Default Navigate Select input/output variable for the atlas name ([`BindingRole::Atlas`]).
pub const NAV_VAR_ATLAS: &str = "NavSelAtlas";
/// Default Navigate Select input/output variable for the cell row ([`BindingRole::Row`]).
pub const NAV_VAR_ROW: &str = "NavSelRow";
/// Default Navigate Select input/output variable for the cell column ([`BindingRole::Col`]).
pub const NAV_VAR_COL: &str = "NavSelCol";
/// Default Navigate Select input/output variable for the collection ([`BindingRole::Collection`]).
pub const NAV_VAR_COLLECTION: &str = "NavSelCollection";
/// Default Navigate Select output variable for the selected cell ref ([`BindingRole::Ref`]).
pub const NAV_VAR_REF: &str = "NavSelRef";

/// Optional start / override sources for Navigate Select.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, crate::Fields)]
pub struct NavInputs {
    /// The variable holding the atlas to start in.
    #[serde(
        rename = "inatlas",
        default,
        skip_serializing_if = "EntityName::<kind::Variable>::is_empty"
    )]
    #[field(advanced, label = "In atlas", kind = Text, section = "Inputs")]
    pub atlas: EntityName<kind::Variable>,
    /// The variable holding the row to start on.
    #[serde(
        rename = "inrow",
        default,
        skip_serializing_if = "EntityName::<kind::Variable>::is_empty"
    )]
    #[field(advanced, label = "In row", kind = Text)]
    pub row: EntityName<kind::Variable>,
    /// The variable holding the column to start on.
    #[serde(
        rename = "incol",
        default,
        skip_serializing_if = "EntityName::<kind::Variable>::is_empty"
    )]
    #[field(advanced, label = "In col", kind = Text)]
    pub col: EntityName<kind::Variable>,
    /// The variable holding the collection within the atlas to start in.
    #[serde(
        rename = "incollection",
        default,
        skip_serializing_if = "EntityName::<kind::Variable>::is_empty"
    )]
    #[field(advanced, label = "In collection", kind = Text)]
    pub collection: EntityName<kind::Variable>,
}

impl Unused for NavInputs {}

impl NavInputs {
    /// Blank-action seeds: bare names matching [`NavOutputs::blank_defaults`] for passthrough.
    pub fn blank_defaults() -> Self {
        Self {
            atlas: NAV_VAR_ATLAS.into(),
            row: NAV_VAR_ROW.into(),
            col: NAV_VAR_COL.into(),
            collection: NAV_VAR_COLLECTION.into(),
        }
    }
}

/// Output variables written by Navigate Select.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, crate::Fields)]
pub struct NavOutputs {
    /// The variable the selected cell's reference is written to.
    #[serde(
        rename = "outputref",
        default,
        skip_serializing_if = "EntityName::<kind::Variable>::is_empty"
    )]
    #[field(advanced, output = Ref, section = "Outputs")]
    pub output_ref: EntityName<kind::Variable>,
    /// The variable the current atlas is written to.
    #[serde(
        rename = "outputatlas",
        default,
        skip_serializing_if = "EntityName::<kind::Variable>::is_empty"
    )]
    #[field(advanced, output = Atlas)]
    pub output_atlas: EntityName<kind::Variable>,
    /// The variable the current row is written to.
    #[serde(
        rename = "outputrow",
        default,
        skip_serializing_if = "EntityName::<kind::Variable>::is_empty"
    )]
    #[field(advanced, output = Row)]
    pub output_row: EntityName<kind::Variable>,
    /// The variable the current column is written to.
    #[serde(
        rename = "outputcol",
        default,
        skip_serializing_if = "EntityName::<kind::Variable>::is_empty"
    )]
    #[field(advanced, output = Col)]
    pub output_col: EntityName<kind::Variable>,
    /// The variable the current collection within the atlas is written to.
    #[serde(
        rename = "outputcollection",
        default,
        skip_serializing_if = "EntityName::<kind::Variable>::is_empty"
    )]
    #[field(advanced, output = Collection)]
    pub output_collection: EntityName<kind::Variable>,
}

impl Unused for NavOutputs {}

impl NavOutputs {
    /// Blank-action seeds: same role names as [`NavInputs::blank_defaults`] for passthrough.
    pub fn blank_defaults() -> Self {
        Self {
            output_ref: NAV_VAR_REF.into(),
            output_atlas: NAV_VAR_ATLAS.into(),
            output_row: NAV_VAR_ROW.into(),
            output_col: NAV_VAR_COL.into(),
            output_collection: NAV_VAR_COLLECTION.into(),
        }
    }
}

/// Moves through an atlas's cells by keys until one is selected.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, crate::Fields)]
pub struct NavigateSelect {
    /// The program whose atlas is navigated.
    #[serde(default, skip_serializing_if = "EntityName::is_empty")]
    #[field(summary = tree)]
    pub program: EntityName<kind::Program>,
    /// The atlas navigated, within the program.
    #[serde(
        rename = "atlas",
        default,
        skip_serializing_if = "EntityName::is_empty"
    )]
    #[field(summary = tree)]
    pub atlas: EntityName<kind::Atlas>,
    #[serde(flatten)]
    pub chords: NavChords,
    #[serde(flatten)]
    pub options: NavOptions,
    /// What the Select chord presses.
    #[serde(default, skip_serializing_if = "crate::is_default")]
    pub select: Press,
    #[serde(flatten)]
    pub inputs: NavInputs,
    #[serde(flatten)]
    pub outputs: NavOutputs,
    /// The Navigate Keys this navigation listens for.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[field(label = "Actions")]
    pub subactions: Vec<Action>,
}

impl Unused for NavigateSelect {}

/// Runtime builtins set inside ForEachRow sub-actions (1-based row index).
pub const FOREACH_ROW_BUILTIN_ROW: &str = "Row";
/// Total line count of the driving (first) ForEachRow source.
pub const FOREACH_ROW_BUILTIN_ROW_COUNT: &str = "RowCount";

/// Cell center X (ForEachCell).
pub const FOREACH_CELL_BUILTIN_X: &str = "CellX";
/// Cell center Y (ForEachCell).
pub const FOREACH_CELL_BUILTIN_Y: &str = "CellY";
/// Current 1-based row index within the Collection (ForEachCell).
pub const FOREACH_CELL_BUILTIN_ROW: &str = "CellRow";
/// Current 1-based column index within the Collection (ForEachCell).
pub const FOREACH_CELL_BUILTIN_COL: &str = "CellCol";
/// Total cells in the selected range (ForEachCell).
pub const FOREACH_CELL_BUILTIN_COUNT: &str = "CellCount";
/// Current cell left edge in screen pixels (ForEachCell).
pub const FOREACH_CELL_BUILTIN_LEFT: &str = "CellLeft";
/// Current cell top edge in screen pixels (ForEachCell).
pub const FOREACH_CELL_BUILTIN_TOP: &str = "CellTop";
/// Current cell right edge in screen pixels (ForEachCell).
pub const FOREACH_CELL_BUILTIN_RIGHT: &str = "CellRight";
/// Current cell bottom edge in screen pixels (ForEachCell).
pub const FOREACH_CELL_BUILTIN_BOTTOM: &str = "CellBottom";

/// A variable the app sets for a macro: its name, and what it holds.
pub type BuiltinVar = (&'static str, &'static str);

/// All ForEachRow runtime builtins.
pub const FOREACH_ROW_BUILTIN_VARS: [BuiltinVar; 2] = [
    (
        FOREACH_ROW_BUILTIN_ROW,
        "Current 1-based row index (ForEachRow)",
    ),
    (
        FOREACH_ROW_BUILTIN_ROW_COUNT,
        "Total row count of the driving source (ForEachRow)",
    ),
];

/// All ForEachCell runtime builtins.
pub const FOREACH_CELL_BUILTIN_VARS: [BuiltinVar; 9] = [
    (
        FOREACH_CELL_BUILTIN_X,
        "Cell center X in screen pixels (ForEachCell)",
    ),
    (
        FOREACH_CELL_BUILTIN_Y,
        "Cell center Y in screen pixels (ForEachCell)",
    ),
    (
        FOREACH_CELL_BUILTIN_ROW,
        "Current 1-based row index in the Collection (ForEachCell)",
    ),
    (
        FOREACH_CELL_BUILTIN_COL,
        "Current 1-based column index in the Collection (ForEachCell)",
    ),
    (
        FOREACH_CELL_BUILTIN_COUNT,
        "Total cells in the selected range (ForEachCell)",
    ),
    (
        FOREACH_CELL_BUILTIN_LEFT,
        "Current cell left edge in screen pixels (ForEachCell)",
    ),
    (
        FOREACH_CELL_BUILTIN_TOP,
        "Current cell top edge in screen pixels (ForEachCell)",
    ),
    (
        FOREACH_CELL_BUILTIN_RIGHT,
        "Current cell right edge in screen pixels (ForEachCell)",
    ),
    (
        FOREACH_CELL_BUILTIN_BOTTOM,
        "Current cell bottom edge in screen pixels (ForEachCell)",
    ),
];

/// Repeats its actions up to its count and, when its condition is on,
/// while that condition holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, crate::Fields)]
pub struct Loop {
    /// Passes to make; empty (written as null) sets no count limit. First,
    /// so its pill leads the row.
    #[serde(default = "LoopCount::value", skip_serializing_if = "LoopCount::is")]
    #[field(summary = tree)]
    pub count: Option<Count>,
    /// A name for this loop, shown in the tree.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[field(summary = tree)]
    pub name: String,
    /// When on, the loop also repeats only while this holds, checked before
    /// each pass; off, it repeats on its count alone.
    #[serde(flatten, default, with = "loop_condition")]
    #[field(label = "While", summary = tip)]
    pub condition: Option<Condition>,
    /// The actions repeated.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[field(label = "Actions")]
    pub subactions: Vec<Action>,
}

impl Default for Loop {
    fn default() -> Self {
        Self {
            count: LoopCount::value(),
            name: String::new(),
            condition: None,
            subactions: Vec::new(),
        }
    }
}

impl Unused for Loop {}

/// Runs its actions when its condition holds, and its else actions when it
/// does not.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, crate::Fields)]
pub struct Conditional {
    /// A name for this test, shown in the tree.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[field(summary = tree)]
    pub name: String,
    #[serde(flatten)]
    pub condition: Condition,
    /// The actions run when the condition holds.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[field(label = "Actions")]
    pub subactions: Vec<Action>,
    /// The actions run when it does not.
    #[serde(rename = "elseactions", default, skip_serializing_if = "Vec::is_empty")]
    pub else_actions: Vec<Action>,
}

impl Unused for Conditional {}

/// Leaves the loop it is in, or skips to its next pass.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, crate::Fields)]
pub struct LoopJump {
    /// Break out of the loop, or continue with its next pass.
    #[field(summary = tree)]
    pub mode: LoopJumpMode,
}

impl Unused for LoopJump {}

/// Runs its actions once per row of its sources.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, crate::Fields)]
pub struct ForEachRow {
    /// A name for this loop, shown in the tree.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[field(summary = tree)]
    pub name: String,
    /// Where the rows come from: each source gives one variable a line per
    /// row.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[field(summary = tree)]
    pub sources: Vec<ListColumn>,
    /// The first row run, counted from 1; empty starts at the first.
    #[serde(
        rename = "startrow",
        default,
        skip_serializing_if = "ScalarValue::is_null"
    )]
    #[field(kind = NumberExpr, summary = tip)]
    pub start_row: ScalarValue,
    /// The last row run; empty ends at the last.
    #[serde(
        rename = "endrow",
        default,
        skip_serializing_if = "ScalarValue::is_null"
    )]
    #[field(kind = NumberExpr, summary = tip)]
    pub end_row: ScalarValue,
    /// The actions run for each row.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[field(label = "Actions")]
    pub subactions: Vec<Action>,
}

impl Unused for ForEachRow {}

/// Runs its actions once per selected search-area cell.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, crate::Fields)]
pub struct ForEachCell {
    /// A name for this loop, shown in the tree.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[field(summary = tree)]
    pub name: String,
    /// The cells visited, picked in a search area's grid.
    #[serde(default)]
    #[field(needed, summary = tip)]
    pub cells: CoordRef<kind::SearchArea>,
    /// The actions run for each cell.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[field(label = "Actions")]
    pub subactions: Vec<Action>,
}

impl Unused for ForEachCell {}

/// Moves the mouse to a point.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, crate::Fields)]
pub struct Move {
    /// Where the mouse goes.
    #[serde(default)]
    #[field(needed, summary = tree)]
    pub point: CoordRef<kind::Point>,
    /// Glide to the point along a curve rather than jumping.
    #[serde(default, skip_serializing_if = "crate::is_default")]
    #[field(summary = tip, section = "Smoothing")]
    pub smooth: bool,
    /// The slowest a glide's step may be.
    #[serde(
        rename = "smoothlow",
        default = "SmoothLow::value",
        skip_serializing_if = "SmoothLow::is"
    )]
    #[field(advanced, kind = Bounded(Bounded::SMOOTH_LOW))]
    pub smooth_low: f64,
    /// The fastest a glide's step may be.
    #[serde(
        rename = "smoothhigh",
        default = "SmoothHigh::value",
        skip_serializing_if = "SmoothHigh::is"
    )]
    #[field(advanced, kind = Bounded(Bounded::SMOOTH_HIGH))]
    pub smooth_high: f64,
    /// The pause between a glide's steps.
    #[serde(
        rename = "smoothdelayms",
        default = "SmoothDelay::value",
        skip_serializing_if = "SmoothDelay::is"
    )]
    #[field(
        advanced,
        label = "Smooth delay ms",
        kind = Bounded(Bounded::SMOOTH_DELAY)
    )]
    pub smooth_delay_ms: Millis<i32>,
}

impl Default for Move {
    fn default() -> Self {
        Self {
            point: CoordRef::Unset,
            smooth: false,
            smooth_low: SmoothLow::value(),
            smooth_high: SmoothHigh::value(),
            smooth_delay_ms: SmoothDelay::value(),
        }
    }
}

/// A move that jumps has no glide to tune.
impl Unused for Move {
    fn unused(&self, field: FieldId<Self>) -> bool {
        !self.smooth
            && (field == Self::SMOOTH_LOW
                || field == Self::SMOOTH_HIGH
                || field == Self::SMOOTH_DELAY_MS)
    }
}

/// Moves the mouse through a recorded mouse path, at the speed it was
/// recorded.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, crate::Fields)]
pub struct FollowPath {
    /// The recorded movement.
    #[serde(default)]
    #[field(needed, summary = tree)]
    pub path: CoordRef<kind::MousePath>,
    /// Where the path begins; empty begins where the mouse is.
    #[serde(default, skip_serializing_if = "CoordRef::is_unset")]
    #[field(summary = tip)]
    pub start: CoordRef<kind::Point>,
}

impl Unused for FollowPath {}

/// Turns the mouse wheel three notches.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, crate::Fields)]
pub struct Scroll {
    /// Which way the wheel turns.
    #[serde(default, skip_serializing_if = "crate::is_default")]
    #[field(summary = tree)]
    pub direction: ScrollDirection,
}

impl Unused for Scroll {}

/// Types text, one character at a time.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, crate::Fields)]
pub struct Type {
    /// The text typed; it may name variables.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[field(summary = tree)]
    pub text: String,
    /// The pause between characters.
    #[serde(rename = "delayms", default, skip_serializing_if = "crate::is_default")]
    #[field(
        label = "Delay ms",
        kind = Bounded(Bounded::TYPE_DELAY)
    )]
    pub delay_ms: Millis<i32>,
}

impl Unused for Type {}

/// Waits for a time, or until a continue key is pressed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, crate::Fields)]
pub struct Wait {
    /// Wait for a time, or until a continue key is pressed.
    #[serde(
        rename = "waitmode",
        default,
        skip_serializing_if = "crate::is_default"
    )]
    pub mode: WaitMode,
    /// How long a timed wait lasts: a number or an expression.
    #[serde(default = "WaitTime::value", skip_serializing_if = "WaitTime::is")]
    #[field(label = "Time (ms)", kind = NumberExpr, summary = tree)]
    pub time: Millis<ScalarValue>,
    /// What the wait shows while it waits for the continue key.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[field(summary = tree)]
    pub message: String,
    /// The keys that end the wait.
    #[serde(rename = "continuekey", default, skip_serializing_if = "Vec::is_empty")]
    #[field(label = "Continue keys", needed, summary = tree)]
    pub continue_key: Vec<Key>,
}

impl Default for Wait {
    fn default() -> Self {
        Self {
            mode: WaitMode::default(),
            time: WaitTime::value(),
            message: String::new(),
            continue_key: Vec::new(),
        }
    }
}

/// A timed wait has no continue key; one that waits for a key has no time.
impl Unused for Wait {
    fn unused(&self, field: FieldId<Self>) -> bool {
        match self.mode {
            WaitMode::Timed => field == Self::MESSAGE || field == Self::CONTINUE_KEY,
            WaitMode::ContinueKey => field == Self::TIME,
        }
    }
}

/// Sets variables.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, crate::Fields)]
pub struct SetVariable {
    /// The variables set, each to its value, in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[field(needed, summary = tree)]
    pub assignments: Vec<VariableAssignment>,
}

impl Unused for SetVariable {}

/// Writes a variable's value to a file.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, crate::Fields)]
pub struct SaveVariable {
    /// The variable whose value is written.
    #[serde(rename = "variablename")]
    #[field(label = "Variable", kind = Text, needed, summary = tree)]
    pub variable_name: EntityName<kind::Variable>,
    /// The file written to.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[field(needed, summary = tree)]
    pub destination: String,
    /// Add to the end of the file rather than replacing it.
    #[serde(default, skip_serializing_if = "crate::is_default")]
    #[field(summary = tree)]
    pub append: bool,
    /// End what is added with a new line.
    #[serde(
        rename = "appendnewline",
        default,
        skip_serializing_if = "crate::is_default"
    )]
    pub append_newline: bool,
}

impl Unused for SaveVariable {}

/// Asks the user questions; each answer is written to a variable.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, crate::Fields)]
pub struct Prompt {
    /// What the prompt says above its questions.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[field(summary = tree)]
    pub message: String,
    /// The questions asked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[field(needed, summary = tree)]
    pub questions: Vec<PromptQuestion>,
}

impl Unused for Prompt {}

/// Brings a window to the front.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, crate::Fields)]
pub struct FocusWindow {
    /// The app whose window is focused.
    #[serde(
        rename = "processpath",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    #[field(label = "App", needed, summary = tip)]
    pub process_path: String,
    /// The title of the window focused.
    #[serde(
        rename = "windowtitle",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    #[field(needed, summary = tree)]
    pub window_title: String,
    /// Focus the window that held focus before the run's last Focus Window
    /// instead; the app and title are kept so the toggle can flip back.
    #[serde(default, skip_serializing_if = "crate::is_default")]
    #[field(label = "Previous window", summary = tree)]
    pub previous: bool,
}

/// Focusing the previous window names no app or title.
impl Unused for FocusWindow {
    fn unused(&self, field: FieldId<Self>) -> bool {
        self.previous && (field == Self::PROCESS_PATH || field == Self::WINDOW_TITLE)
    }
}

/// Runs another macro.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, crate::Fields)]
pub struct RunMacro {
    /// The macro run.
    #[serde(
        rename = "macroname",
        default,
        skip_serializing_if = "EntityName::is_empty"
    )]
    #[field(label = "Macro", needed, summary = tree)]
    pub macro_name: EntityName<kind::Macro>,
}

impl Unused for RunMacro {}

/// A chord of its own inside a Navigate Select: pressing it runs its
/// actions.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, crate::Fields)]
pub struct NavigateKey {
    /// A name for this key.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// The keys that run this branch.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[field(needed, summary = tree)]
    pub chord: Vec<Key>,
    /// Leave the Navigate Select once its actions finish.
    #[serde(default, skip_serializing_if = "crate::is_default")]
    #[field(summary = tree)]
    pub exit: bool,
    /// The actions run when the chord is pressed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[field(label = "Actions")]
    pub subactions: Vec<Action>,
}

impl Unused for NavigateKey {}

/// One action's behaviour and fields. Serialized internally tagged: the
/// variant is the wire `type` key ([`ActionType::key`]), fields sit beside it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ActionKind {
    Loop(Loop),
    Conditional(Conditional),
    ImageSearch(Box<ImageSearch>),
    Ocr(Box<Ocr>),
    FindPixel(Box<FindPixel>),
    ForEachRow(ForEachRow),
    ForEachCell(ForEachCell),
    Wait(Wait),
    Prompt(Prompt),
    Move(Move),
    FollowPath(FollowPath),
    /// A press of a key or a mouse button.
    Press(Press),
    Scroll(Scroll),
    Type(Type),
    SetVariable(SetVariable),
    SaveVariable(SaveVariable),
    FocusWindow(FocusWindow),
    RunMacro(RunMacro),
    /// Interactive grid navigator. Built-in chords move / select / back; each
    /// [`NavigateKey`] child is a user-defined chord that runs its branch.
    NavigateSelect(Box<NavigateSelect>),
    NavigateKey(NavigateKey),
    LoopJump(LoopJump),
}

/// The fields every action carries beside its type's own.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, crate::Fields)]
pub struct ActionFlags {
    /// Skip this action, and anything it would run, when the macro runs.
    #[serde(default, skip_serializing_if = "crate::is_default")]
    pub disabled: bool,
    /// Whether the Else folder shows: on shows it, off hides it without
    /// dropping its actions, unset shows it only when it has actions.
    #[serde(
        default,
        rename = "elseenabled",
        skip_serializing_if = "Option::is_none"
    )]
    pub else_enabled: Option<bool>,
}

impl Unused for ActionFlags {}

/// One node in a macro action tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Action {
    /// Who the action is while Sqyre runs: new on each load, never saved.
    #[serde(skip)]
    pub id: EntityId<kind::Action>,
    #[serde(flatten)]
    pub flags: ActionFlags,
    /// What the action does, with its type's own fields.
    #[serde(flatten)]
    pub kind: ActionKind,
}

impl Action {
    /// New action with a fresh runtime id.
    pub fn new(kind: ActionKind) -> Self {
        Self {
            id: EntityId::new(),
            flags: ActionFlags::default(),
            kind,
        }
    }

    pub fn type_key(&self) -> &'static str {
        self.kind.type_key()
    }

    pub fn action_type(&self) -> ActionType {
        self.kind.action_type()
    }

    pub fn is_branch(&self) -> bool {
        self.kind.is_branch()
    }

    pub fn children(&self) -> &[Action] {
        self.kind.children()
    }

    pub fn children_mut(&mut self) -> Option<&mut Vec<Action>> {
        self.kind.children_mut()
    }

    /// Else-branch children for Conditional / detection actions (`None` otherwise).
    pub fn else_children(&self) -> Option<&[Action]> {
        self.kind.else_actions()
    }

    pub fn else_children_mut(&mut self) -> Option<&mut Vec<Action>> {
        self.kind.else_actions_mut()
    }

    /// Apply `f` to every child and Else-branch child.
    pub fn for_each_child_mut(&mut self, mut f: impl FnMut(&mut Action)) {
        if let Some(kids) = self.children_mut() {
            for kid in kids.iter_mut() {
                f(kid);
            }
        }
        if let Some(kids) = self.else_children_mut() {
            for kid in kids.iter_mut() {
                f(kid);
            }
        }
    }

    /// Give this action and all children / Else children new identities.
    pub fn reassign_uids(&mut self) {
        self.id = EntityId::new();
        self.for_each_child_mut(|kid| kid.reassign_uids());
    }

    /// [`ActionType::has_else`].
    pub fn has_else(&self) -> bool {
        self.kind.has_else()
    }

    /// Else folder is painted and its children may run.
    ///
    /// Off until the user adds it, except a saved action that already has else
    /// children and never stored [`Self::else_enabled`].
    pub fn else_folder_visible(&self) -> bool {
        if !self.has_else() {
            return false;
        }
        match self.flags.else_enabled {
            Some(on) => on,
            None => self.else_children().is_some_and(|kids| !kids.is_empty()),
        }
    }

    /// Show the Else folder. No-op when this kind has no else list or it is already shown.
    pub fn enable_else_folder(&mut self) -> bool {
        if !self.has_else() || self.else_folder_visible() {
            return false;
        }
        self.flags.else_enabled = Some(true);
        true
    }

    /// Hide the Else folder. Children in the else list stay put.
    pub fn disable_else_folder(&mut self) -> bool {
        if !self.else_folder_visible() {
            return false;
        }
        self.flags.else_enabled = Some(false);
        true
    }

    pub fn display_name(&self) -> String {
        self.kind.display_name()
    }
}

/// Creates the empty macro root loop (`name: root`, count 1).
pub fn root_loop(subactions: Vec<Action>) -> Action {
    Action {
        id: EntityId::new(),
        flags: ActionFlags::default(),
        kind: ActionKind::Loop(Loop {
            name: "root".into(),
            count: Some(crate::Count::Times(1)),
            condition: None,
            subactions,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DEFAULT_WAIT_TIME_MS;

    #[test]
    fn press_state_deserializes_up_down_tap() {
        assert!(serde_yaml::from_str::<PressState>("true").is_err());
        assert!(serde_yaml::from_str::<PressState>("false").is_err());
        assert!(serde_yaml::from_str::<PressState>("\"true\"").is_err());
        assert!(serde_yaml::from_str::<PressState>("\"false\"").is_err());
        assert_eq!(
            serde_yaml::from_str::<PressState>("tap").unwrap(),
            PressState::Tap
        );
        assert_eq!(
            serde_yaml::from_str::<PressState>("down").unwrap(),
            PressState::Down
        );
        assert!(serde_yaml::from_str::<PressState>("bogus").is_err());
    }

    /// action-tree.md: Navigate Select's select is a press.
    #[test]
    fn a_navigate_select_saves_its_select_as_a_press() {
        let mut data = NavigateSelect::default();
        let yaml = |d: &NavigateSelect| serde_yaml::to_string(d).unwrap();
        assert!(!yaml(&data).contains("select:"), "{}", yaml(&data));
        data.select = Press::new(PressInput::Key(crate::Key::E), PressState::Down);
        let written = yaml(&data);
        assert!(
            written.contains("select:\n  key: e\n  state: down\n"),
            "{written}"
        );
        let read: NavigateSelect = serde_yaml::from_str(&written).unwrap();
        assert_eq!(read.select, data.select);
    }

    /// action-tree.md: Loop repeats while its condition holds when it has
    /// one; there is no separate While.
    #[test]
    fn a_loop_condition_is_on_when_its_clauses_or_match_are_written() {
        let read = |yaml: &str| match serde_yaml::from_str::<ActionKind>(yaml).unwrap() {
            ActionKind::Loop(Loop { condition, .. }) => condition,
            other => panic!("not a loop: {other:?}"),
        };
        assert_eq!(read("type: loop\nname: l"), None);
        let on = read("type: loop\nname: l\nclauses:\n- {left: a, operator: '==', right: b}");
        assert_eq!(on.as_ref().map(|c| c.clauses.len()), Some(1));
        assert_eq!(on.unwrap().match_mode, MatchMode::All);
        let any = read("type: loop\nname: l\nmatch: any").unwrap();
        assert_eq!((any.match_mode, any.clauses.len()), (MatchMode::Any, 0));
        assert!(serde_yaml::from_str::<ActionKind>("type: while\nname: w").is_err());

        let write = |condition| {
            let kind = ActionKind::Loop(Loop {
                name: "l".into(),
                count: None,
                condition,
                subactions: Vec::new(),
            });
            let yaml = serde_yaml::to_string(&kind).unwrap();
            assert_eq!(serde_yaml::from_str::<ActionKind>(&yaml).unwrap(), kind);
            yaml
        };
        assert!(!write(None).contains("clauses"));
        assert!(write(Some(Condition::default())).contains("clauses: []"));
        assert!(!write(Some(Condition::default())).contains("match"));
    }

    #[test]
    fn condition_operator_strict_rejects_unknown() {
        assert_eq!(
            ConditionOperator::try_parse("=="),
            Some(ConditionOperator::Equals)
        );
        assert_eq!(
            ConditionOperator::try_parse("CONTAINS"),
            Some(ConditionOperator::Contains)
        );
        assert_eq!(ConditionOperator::try_parse("nope"), None);
    }

    #[test]
    fn condition_operator_deserialize_rejects_unknown() {
        let err = serde_yaml::from_str::<ConditionClause>("operator: bogus\nleft: a\nright: b")
            .unwrap_err();
        assert!(
            err.to_string().contains("unknown ConditionOperator"),
            "{err}"
        );
    }

    #[test]
    fn string_enums_parse_aliases_and_reject_unknown() {
        assert!(MouseButton::try_parse("center").is_none());
        assert!(MouseButton::try_parse("CENTER").is_none());
        assert!(MouseButton::try_parse("").is_none());
        assert!(MouseButton::try_parse("nope").is_none());
        assert_eq!(MatchMode::try_parse("any"), Some(MatchMode::Any));
        assert_eq!(
            RepeatMode::try_parse("repeatwhilefound"),
            Some(RepeatMode::RepeatWhileFound)
        );
        assert_eq!(
            RepeatMode::try_parse("waitwhilefound"),
            Some(RepeatMode::WaitWhileFound)
        );
        assert_eq!(
            RepeatMode::try_parse("repeatuntilfound"),
            Some(RepeatMode::RepeatUntilFound)
        );
        assert_eq!(MaskShape::try_parse("circle"), Some(MaskShape::Circle));
        assert!(MouseButton::try_parse("scroll").is_none());
        assert_eq!(
            MatchGrouping::try_parse("column"),
            Some(MatchGrouping::Column)
        );
        assert!(MatchGrouping::try_parse("").is_none());
    }

    /// Serializes every variant of `all` and checks it writes its wire key
    /// and decodes back to itself.
    fn assert_wire_round_trip<T>(all: &[T], keys: &[&str])
    where
        T: Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        assert_eq!(all.len(), keys.len());
        for (v, &key) in all.iter().zip(keys) {
            let yaml = serde_yaml::to_string(v).unwrap();
            assert_eq!(serde_yaml::from_str::<String>(&yaml).unwrap(), key);
            assert_eq!(&serde_yaml::from_str::<T>(&yaml).unwrap(), v, "{key}");
        }
    }

    /// A labeled enum's choices are its values, each its wire string and
    /// label, in order.
    #[test]
    fn choices_are_each_value_with_its_label() {
        macro_rules! choices {
            ($($T:ty),+ $(,)?) => {$(
                let pairs: Vec<_> = <$T>::ALL.iter().map(|v| (v.as_str(), v.label())).collect();
                let choices: Vec<_> = <$T>::CHOICES.iter().map(|c| (c.wire, c.label)).collect();
                assert_eq!(choices, pairs, "{}", stringify!($T));
            )+};
        }
        choices!(
            MatchMethod,
            MouseButton,
            PromptQuestionKind,
            crate::HotkeyTrigger
        );
    }

    #[test]
    fn string_enums_round_trip_their_wire_keys() {
        macro_rules! round_trip {
            ($($T:ty),+ $(,)?) => {$( assert_wire_round_trip(<$T>::ALL, <$T>::KEYS); )+};
        }
        round_trip!(
            crate::PlaneFlip,
            crate::Key,
            crate::VariableType,
            MatchMethod,
            crate::OcrMatchMode,
            MatchMode,
            WaitMode,
            RepeatMode,
            MouseButton,
            ScrollDirection,
            LoopJumpMode,
            PressState,
            MaskShape,
            MatchGrouping,
            ItemSortBy,
            ItemSortThen,
            ConditionOperator,
            PromptQuestionKind,
        );
    }

    #[test]
    fn template_and_ocr_mode_pickers_have_ui_text() {
        use crate::{OcrMatchMode, PlaneFlip};
        let mut texts: Vec<_> = MatchMethod::ALL
            .iter()
            .map(|m| (m.label(), m.ui_hint()))
            .collect();
        texts.extend(PlaneFlip::ALL.iter().map(|m| (m.label(), m.ui_hint())));
        texts.extend(OcrMatchMode::ALL.iter().map(|m| (m.label(), m.ui_hint())));
        for (label, hint) in texts {
            assert!(!label.is_empty() && !hint.is_empty(), "{label:?}");
        }
    }

    #[test]
    fn string_enums_deserialize_reject_unknown_wire() {
        let err = serde_yaml::from_str::<MouseButton>("bogus").unwrap_err();
        assert!(err.to_string().contains("unknown MouseButton"), "{err}");
        let err = serde_yaml::from_str::<RepeatMode>("not-a-mode").unwrap_err();
        assert!(err.to_string().contains("unknown RepeatMode"), "{err}");
        let err = serde_yaml::from_str::<MatchGrouping>("diagonal").unwrap_err();
        assert!(err.to_string().contains("unknown MatchGrouping"), "{err}");
        assert!(serde_yaml::from_str::<MouseButton>("\"\"").is_err());
        assert!(serde_yaml::from_str::<MouseButton>("center").is_err());
        assert!(serde_yaml::from_str::<MouseButton>("\"center\"").is_err());
    }

    /// action-tree.md: turning the wheel is its own Scroll action, not a
    /// button a press names.
    #[test]
    fn scroll_is_its_own_action_not_a_pressed_button() {
        assert!(serde_yaml::from_str::<ActionKind>("type: press\nbutton: scroll").is_err());
        let scroll: ActionKind = serde_yaml::from_str("type: scroll").unwrap();
        assert_eq!(
            scroll,
            ActionKind::Scroll(Scroll {
                direction: ScrollDirection::Down
            })
        );
        let up: ActionKind = serde_yaml::from_str("type: scroll\ndirection: up").unwrap();
        assert_eq!(
            up,
            ActionKind::Scroll(Scroll {
                direction: ScrollDirection::Up
            })
        );
        assert!(serde_yaml::from_str::<ActionKind>("type: scroll\ndirection: left").is_err());
    }

    #[test]
    fn omitted_wait_time_defaults_to_one_second() {
        let action: Action = serde_yaml::from_str("type: wait").unwrap();
        match action.kind {
            ActionKind::Wait(Wait { mode, time, .. }) => {
                assert_eq!(mode, WaitMode::Timed);
                assert_eq!(time, Millis(ScalarValue::Int(DEFAULT_WAIT_TIME_MS)));
            }
            other => panic!("expected Wait, got {other:?}"),
        }
    }

    #[test]
    fn root_loop_is_named_root() {
        let root = root_loop(vec![]);
        match &root.kind {
            ActionKind::Loop(Loop { name, .. }) => assert_eq!(name, "root"),
            _ => panic!("expected loop"),
        }
    }

    fn ms(n: u32) -> NonZeroU32 {
        NonZeroU32::new(n).unwrap()
    }

    #[test]
    fn a_wait_without_seconds_has_no_time_limit_and_zero_looks_once() {
        let mut wait = WaitTilFoundConfig {
            repeat_mode: RepeatMode::WaitUntilFound,
            wait_til_found_seconds: Seconds(Some(0.5)),
            ..Default::default()
        };
        assert_eq!(
            wait.time_limit(),
            Some(std::time::Duration::from_millis(500))
        );
        assert!(wait.wait_until_found_active());

        wait.wait_til_found_seconds = Seconds(Some(0.0));
        assert!(!wait.wait_until_found_active());

        wait.wait_til_found_seconds = Seconds(None);
        assert_eq!(wait.time_limit(), None);
        assert!(wait.wait_until_found_active());
    }

    #[test]
    fn a_repeat_without_a_cap_runs_to_the_loop_limit() {
        let mut wait = WaitTilFoundConfig {
            repeat_mode: RepeatMode::RepeatUntilFound,
            ..Default::default()
        };
        assert_eq!(wait.max_iterations_or(ms(100_000)), ms(100_000));
        wait.max_iterations = Some(ms(3));
        assert_eq!(wait.max_iterations_or(ms(100_000)), ms(3));
    }

    #[test]
    fn the_gap_between_looks_is_the_interval_or_a_shorter_time_limit() {
        use RepeatMode::{
            Once, RepeatUntilFound, RepeatWhileFound, WaitUntilFound, WaitWhileFound,
        };
        for (mode, seconds, interval, gap) in [
            (Once, None, Some(20), None),
            (WaitUntilFound, None, None, Some(500)),
            (WaitUntilFound, Some(2.0), Some(200), Some(200)),
            (WaitUntilFound, Some(0.0), Some(200), None),
            (WaitWhileFound, Some(0.2), None, Some(200)),
            (RepeatUntilFound, Some(0.2), None, Some(500)),
            (RepeatWhileFound, None, Some(20), Some(20)),
        ] {
            let wait = WaitTilFoundConfig {
                repeat_mode: mode,
                wait_til_found_seconds: Seconds(seconds),
                wait_til_found_interval_ms: Millis(interval.map(ms)),
                ..Default::default()
            };
            assert_eq!(
                wait.look_gap(ms(500)),
                gap.map(std::time::Duration::from_millis),
                "{mode:?} {seconds:?} {interval:?}"
            );
        }
    }
}
