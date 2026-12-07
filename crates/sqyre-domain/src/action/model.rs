//! Action identity, enums, payloads, [`Action`], and [`ActionKind`].
//!
//! Leaf module so tree/wire_schema import types here instead of through `action/mod.rs`.

#[path = "action_serde.rs"]
mod action_serde;
#[path = "wire_keys.rs"]
mod wire_keys;

pub use wire_keys::ActionType;

pub use crate::match_method::MatchMethod;
use crate::{
    CoordinateRef, ScalarValue, CELL_COORDINATES, DEFAULT_SEARCH_AREA, GENERAL_PROGRAM,
    IMAGE_SEARCH_REFERENCE, PROGRAM_DELIMITER,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Declares a C-like string enum with `ALL`, `as_str`, `try_parse`, `parse`, `Display`, `From`, and serde.
///
/// The first literal for each variant is the canonical wire/UI string. Additional
/// `| "alias"` literals are accepted by `parse` only. Parsing is case-insensitive
/// after trim; unknown values map to [`Default`].
#[macro_export]
macro_rules! string_enum {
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
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
        $vis enum $Name {
            $(
                $(#[$variant_meta])*
                $Variant,
            )+
        }

        impl $Name {
            pub const ALL: &'static [Self] = &[$(Self::$Variant,)+];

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

            pub fn parse(s: &str) -> Self {
                Self::try_parse(s).unwrap_or_default()
            }
        }

        impl std::fmt::Display for $Name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }

        impl From<&str> for $Name {
            fn from(s: &str) -> Self {
                Self::parse(s)
            }
        }

        impl From<String> for $Name {
            fn from(s: String) -> Self {
                Self::parse(&s)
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

/// Runtime action identity. Empty UUID string marks the macro root loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ActionId(pub Uuid);

impl ActionId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }

    pub fn root() -> Self {
        Self(Uuid::nil())
    }

    pub fn is_root(self) -> bool {
        self.0.is_nil()
    }

    pub fn as_str(self) -> String {
        self.to_string()
    }

    /// Stable tree id for the Else directory under a branch that has an else list.
    ///
    /// Xor is reversible so [`Self::else_folder_owner`] can recover the parent.
    pub fn else_folder(parent: Self) -> Self {
        Self(Uuid::from_u128(parent.0.as_u128() ^ ELSE_FOLDER_ID_XOR))
    }

    /// Inverse of [`Self::else_folder`].
    pub fn else_folder_owner(else_id: Self) -> Self {
        Self(Uuid::from_u128(else_id.0.as_u128() ^ ELSE_FOLDER_ID_XOR))
    }
}

/// Marker xor so Else folder ids never collide with normal v4 action ids in practice.
const ELSE_FOLDER_ID_XOR: u128 = 0xE15E_A11C_E000_0000_0000_0000_0000_0001;

impl<'de> Deserialize<'de> for ActionId {
    /// Fails on a malformed `uid` rather than silently minting a fresh id —
    /// a corrupt id must surface as a decode error so callers (e.g.
    /// `Database::from_yaml_with_warnings`) can warn and skip the action's
    /// macro, instead of quietly renaming an action out from under the user.
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = String::deserialize(deserializer)?;
        Uuid::parse_str(&s)
            .map(ActionId)
            .map_err(|e| serde::de::Error::custom(format!("invalid action id {s:?}: {e}")))
    }
}

impl std::fmt::Display for ActionId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.is_root() {
            Ok(())
        } else {
            write!(f, "{}", self.0)
        }
    }
}

impl Default for ActionId {
    fn default() -> Self {
        Self::new()
    }
}

pub const DEFAULT_SMOOTH_LOW: f64 = 0.05;
pub const DEFAULT_SMOOTH_HIGH: f64 = 0.20;
pub const DEFAULT_SMOOTH_DELAY_MS: i32 = 1;

/// Pause seeded into a new Wait action, and the value used when YAML omits `time`.
pub const DEFAULT_WAIT_TIME_MS: i64 = 1000;

/// Gaussian blur amount for template match / OCR preprocess (`<= 0` skips blur).
pub const MIN_MATCH_BLUR: i32 = 0;
pub const MAX_MATCH_BLUR: i32 = 99;

/// Percent of the search crop used for Image Search / Match Check (`100` = full res).
pub const MIN_MATCH_SCALE_PERCENT: i32 = 10;
pub const MAX_MATCH_SCALE_PERCENT: i32 = 100;
pub const DEFAULT_MATCH_SCALE_PERCENT: i32 = 100;

pub const MIN_MATCH_TOLERANCE: f64 = 0.0;
pub const MAX_NORMED_MATCH_TOLERANCE: f64 = 1.0;

/// Per-channel color distance for Find Pixel (wire format 0–100).
pub const MIN_COLOR_TOLERANCE: i32 = 0;
pub const MAX_COLOR_TOLERANCE: i32 = 100;

pub const MIN_OCR_THRESHOLD: i32 = 0;
pub const MAX_OCR_THRESHOLD: i32 = 255;
pub const MIN_OCR_RESIZE: f64 = 0.01;
pub const MAX_OCR_RESIZE: f64 = 10.0;

pub const MIN_TYPE_DELAY_MS: i32 = 0;
pub const MAX_TYPE_DELAY_MS: i32 = 10_000;

pub const MIN_SMOOTH_DELAY_MS: i32 = 0;
pub const MAX_SMOOTH_DELAY_MS: i32 = 10_000;

pub const MIN_DETECTION_INTERVAL_MS: i32 = 0;
pub const MAX_DETECTION_INTERVAL_MS: i32 = 3_600_000;

#[inline]
pub fn clamp_match_blur(v: i32) -> i32 {
    v.clamp(MIN_MATCH_BLUR, MAX_MATCH_BLUR)
}

#[inline]
pub fn clamp_match_scale_percent(v: i32) -> i32 {
    v.clamp(MIN_MATCH_SCALE_PERCENT, MAX_MATCH_SCALE_PERCENT)
}

#[inline]
pub fn clamp_match_tolerance(v: f64) -> f64 {
    v.clamp(MIN_MATCH_TOLERANCE, MAX_NORMED_MATCH_TOLERANCE)
}

#[inline]
pub fn clamp_color_tolerance(v: i32) -> i32 {
    v.clamp(MIN_COLOR_TOLERANCE, MAX_COLOR_TOLERANCE)
}

#[inline]
pub fn clamp_ocr_threshold(v: i32) -> i32 {
    v.clamp(MIN_OCR_THRESHOLD, MAX_OCR_THRESHOLD)
}

#[inline]
pub fn clamp_ocr_resize(v: f64) -> f64 {
    v.clamp(MIN_OCR_RESIZE, MAX_OCR_RESIZE)
}

crate::string_enum! {
    /// How condition clauses are combined.
    pub enum MatchMode {
        #[default]
        All = "all",
        Any = "any",
    }
}

crate::string_enum! {
    /// Wait either sleeps for [`ActionKind::Wait::time`] or blocks on a continue chord.
    pub enum WaitMode {
        #[default]
        Timed = "timed",
        ContinueKey = "continuekey",
    }
}

impl WaitMode {
    pub fn ui_label(self) -> &'static str {
        match self {
            Self::Timed => "Timed",
            Self::ContinueKey => "Continue key",
        }
    }
}

crate::string_enum! {
    /// Image-search / OCR / find-pixel wait and repeat modes.
    ///
    /// Wait modes poll silently, then run the branch once. Repeat modes run the
    /// branch each iteration until the stop condition.
    pub enum RepeatMode {
        #[default]
        Once = "once",
        WaitUntilFound = "waituntilfound",
        WaitWhileFound = "waitwhilefound",
        RepeatUntilFound = "repeatuntilfound",
        RepeatWhileFound = "repeatwhilefound",
    }
}

crate::string_enum! {
    /// Mouse button for click / navigate-select.
    pub enum MouseButton {
        #[default]
        Left = "left",
        Right = "right",
        Middle = "middle",
        /// Scroll-wheel click / scroll action.
        Scroll = "scroll",
    }
}

impl MouseButton {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Middle => "Middle",
            Self::Scroll => "Scroll",
        }
    }
}

crate::string_enum! {
    /// Exit the enclosing loop, or skip to its next iteration.
    pub enum LoopJumpMode {
        #[default]
        Break = "break",
        Continue = "continue",
    }
}

/// Press / release phase for click and key actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PressState {
    Up,
    #[default]
    Down,
    Tap,
}

impl PressState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Down => "down",
            Self::Tap => "tap",
        }
    }

    pub fn try_parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "up" => Some(Self::Up),
            "down" => Some(Self::Down),
            "tap" => Some(Self::Tap),
            _ => None,
        }
    }

    pub fn parse(s: &str) -> Self {
        Self::try_parse(s).unwrap_or_default()
    }

    pub const fn is_down(self) -> bool {
        matches!(self, Self::Down)
    }
}

impl std::fmt::Display for PressState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for PressState {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::try_parse(s).ok_or_else(|| {
            format!(
                "unknown PressState {:?}; expected one of: up, down, tap",
                s.trim()
            )
        })
    }
}

impl From<&str> for PressState {
    fn from(s: &str) -> Self {
        Self::parse(s)
    }
}

impl serde::Serialize for PressState {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> serde::Deserialize<'de> for PressState {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = <String as serde::Deserialize>::deserialize(deserializer)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

crate::string_enum! {
    /// Overlay / mask geometry.
    pub enum MaskShape {
        #[default]
        Rectangle = "rectangle",
        Circle = "circle",
    }
}

crate::string_enum! {
    /// How detection hits are banded before left/right and top/bottom order.
    pub enum MatchGrouping {
        /// ±5px Y band, then horizontal order (historical default).
        #[default]
        Row = "row",
        /// ±5px X band, then vertical order.
        Column = "column",
        /// No banding: vertical then horizontal.
        None = "none",
    }
}

crate::string_enum! {
    /// Primary key for Image Search item order (search + Items grid).
    pub enum ItemSortBy {
        /// Display name (direction from [`ItemSortThen`] name variants).
        #[default]
        Name = "name",
        /// Grid footprint `rows × cols` (direction from footprint then-variants).
        Footprint = "footprint",
        /// [`ActionKind::ImageSearch`] tag priority list.
        Tags = "tags",
        /// Stored `targets` list order (drag-reorderable).
        Manual = "manual",
    }
}

impl ItemSortBy {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Name => "Name",
            Self::Footprint => "Footprint",
            Self::Tags => "Tags",
            Self::Manual => "Manual",
        }
    }
}

crate::string_enum! {
    /// Within-group / secondary order after [`ItemSortBy`].
    pub enum ItemSortThen {
        #[default]
        NameAsc = "name_asc",
        NameDesc = "name_desc",
        FootprintLarge = "footprint_large",
        FootprintSmall = "footprint_small",
        ListOrder = "list_order",
    }
}

impl ItemSortThen {
    pub const fn label(self) -> &'static str {
        match self {
            Self::NameAsc => "Name A→Z",
            Self::NameDesc => "Name Z→A",
            Self::FootprintLarge => "Larger footprint",
            Self::FootprintSmall => "Smaller footprint",
            Self::ListOrder => "List order",
        }
    }
}

impl MatchGrouping {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Row => "Row",
            Self::Column => "Column",
            Self::None => "None",
        }
    }
}

crate::string_enum! {
    /// Press performed when a Navigate Select chord fires.
    pub enum NavPressMode {
        #[default]
        Click = "click",
        Down = "down",
        Up = "up",
        Hold = "hold",
    }
}

impl NavPressMode {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Click => "Click",
            Self::Down => "Down",
            Self::Up => "Up",
            Self::Hold => "Hold",
        }
    }
}

crate::string_enum! {
    /// Input device for a Navigate Select chord.
    pub enum NavSelectDevice {
        #[default]
        Mouse = "mouse",
        Keyboard = "keyboard",
    }
}

impl NavSelectDevice {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Mouse => "Mouse",
            Self::Keyboard => "Keyboard",
        }
    }
}

/// Comparison used by a [`ConditionClause`].
///
/// Strict wire decode: an unrecognized operator fails to deserialize rather than
/// collapsing into [`Self::Equals`], so a typo cannot silently change branch logic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ConditionOperator {
    #[default]
    Equals,
    NotEquals,
    LessThan,
    LessOrEqual,
    GreaterThan,
    GreaterOrEqual,
    Contains,
    StartsWith,
    EndsWith,
    IsSet,
    IsEmpty,
}

impl ConditionOperator {
    pub const ALL: &'static [Self] = &[
        Self::Equals,
        Self::NotEquals,
        Self::LessThan,
        Self::LessOrEqual,
        Self::GreaterThan,
        Self::GreaterOrEqual,
        Self::Contains,
        Self::StartsWith,
        Self::EndsWith,
        Self::IsSet,
        Self::IsEmpty,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Equals => "==",
            Self::NotEquals => "!=",
            Self::LessThan => "<",
            Self::LessOrEqual => "<=",
            Self::GreaterThan => ">",
            Self::GreaterOrEqual => ">=",
            Self::Contains => "contains",
            Self::StartsWith => "starts with",
            Self::EndsWith => "ends with",
            Self::IsSet => "is set",
            Self::IsEmpty => "is empty",
        }
    }

    pub fn try_parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "==" => Some(Self::Equals),
            "!=" => Some(Self::NotEquals),
            "<" => Some(Self::LessThan),
            "<=" => Some(Self::LessOrEqual),
            ">" => Some(Self::GreaterThan),
            ">=" => Some(Self::GreaterOrEqual),
            "contains" => Some(Self::Contains),
            "starts with" => Some(Self::StartsWith),
            "ends with" => Some(Self::EndsWith),
            "is set" => Some(Self::IsSet),
            "is empty" => Some(Self::IsEmpty),
            _ => None,
        }
    }

    pub fn accepted_values() -> String {
        Self::ALL
            .iter()
            .map(|v| v.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// True when the operator only looks at the left operand (`is set`, `is empty`).
    pub const fn is_unary(self) -> bool {
        matches!(self, Self::IsSet | Self::IsEmpty)
    }

    /// True when the operator reads the *name* of the left operand rather than its value.
    pub const fn reads_variable_name(self) -> bool {
        matches!(self, Self::IsSet)
    }
}

impl std::fmt::Display for ConditionOperator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for ConditionOperator {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::try_parse(s).ok_or_else(|| {
            format!(
                "unknown ConditionOperator {:?}; expected one of: {}",
                s.trim(),
                Self::accepted_values()
            )
        })
    }
}

impl serde::Serialize for ConditionOperator {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.as_str())
    }
}

impl<'de> serde::Deserialize<'de> for ConditionOperator {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = <String as serde::Deserialize>::deserialize(deserializer)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConditionClause {
    #[serde(default)]
    pub left: ScalarValue,
    #[serde(default)]
    pub operator: ConditionOperator,
    #[serde(default)]
    pub right: ScalarValue,
}

pub(crate) fn default_true() -> bool {
    true
}

pub(crate) fn is_true(b: &bool) -> bool {
    *b
}

pub(crate) fn is_false(b: &bool) -> bool {
    !*b
}

pub(crate) fn is_zero_i32(v: &i32) -> bool {
    *v == 0
}

pub(crate) fn is_zero_f64(v: &f64) -> bool {
    *v == 0.0
}

pub(crate) fn is_default_image_blur(v: &i32) -> bool {
    *v == 5
}

pub(crate) fn default_image_blur() -> i32 {
    5
}

pub(crate) fn default_match_scale_percent() -> i32 {
    DEFAULT_MATCH_SCALE_PERCENT
}

pub(crate) fn is_default_match_scale_percent(v: &i32) -> bool {
    *v == DEFAULT_MATCH_SCALE_PERCENT
}

pub(crate) fn default_ocr_blur() -> i32 {
    1
}

pub(crate) fn is_default_ocr_blur(v: &i32) -> bool {
    *v == 1
}

pub(crate) fn default_resize() -> f64 {
    1.0
}

pub(crate) fn is_default_resize(v: &f64) -> bool {
    (*v - 1.0).abs() < f64::EPSILON
}

pub(crate) fn is_default_ocr_match_mode(v: &crate::OcrMatchMode) -> bool {
    *v == crate::OcrMatchMode::default()
}

pub(crate) fn default_ocr_text() -> String {
    "ocrText".into()
}

pub(crate) fn is_default_ocr_text(s: &str) -> bool {
    s.is_empty() || s == "ocrText"
}

pub(crate) fn default_target_color() -> String {
    "ffffff".into()
}

pub(crate) fn is_default_target_color(s: &str) -> bool {
    s.is_empty() || s == "ffffff"
}

fn default_found_x() -> String {
    "foundX".into()
}

fn default_found_y() -> String {
    "foundY".into()
}

fn is_default_found_x(s: &str) -> bool {
    s.is_empty() || s == "foundX"
}

fn is_default_found_y(s: &str) -> bool {
    s.is_empty() || s == "foundY"
}

pub(crate) fn default_loop_count() -> ScalarValue {
    ScalarValue::Int(1)
}

pub(crate) fn default_wait_time() -> ScalarValue {
    ScalarValue::Int(DEFAULT_WAIT_TIME_MS)
}

impl Default for ConditionClause {
    fn default() -> Self {
        Self {
            left: ScalarValue::String(String::new()),
            operator: ConditionOperator::Equals,
            right: ScalarValue::String(String::new()),
        }
    }
}

/// Accessibility screenshots are refused when closer together than this
/// (AOSP `ACCESSIBILITY_TAKE_SCREENSHOT_REQUEST_INTERVAL_TIMES_MS`).
/// Keep in step with `MIN_GAP` in `sqyre-android`'s bridge.
pub const SCREENSHOT_MIN_GAP_MS: i32 = 333;

/// Unset detection poll interval on Android. At or above [`SCREENSHOT_MIN_GAP_MS`],
/// so a default wait or repeat loop can use screenshots.
pub const ANDROID_POLL_INTERVAL_MS: i32 = 500;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WaitTilFoundConfig {
    #[serde(rename = "repeatmode", default)]
    pub repeat_mode: RepeatMode,
    #[serde(
        rename = "waittilfoundseconds",
        default,
        skip_serializing_if = "is_zero_f64"
    )]
    pub wait_til_found_seconds: f64,
    #[serde(
        rename = "waittilfoundintervalms",
        default,
        skip_serializing_if = "is_zero_i32"
    )]
    pub wait_til_found_interval_ms: i32,
    #[serde(rename = "maxiterations", default, skip_serializing_if = "is_zero_i32")]
    pub max_iterations: i32,
}

impl Default for WaitTilFoundConfig {
    fn default() -> Self {
        Self {
            repeat_mode: RepeatMode::Once,
            wait_til_found_seconds: 0.0,
            wait_til_found_interval_ms: 0,
            max_iterations: 0,
        }
    }
}

impl WaitTilFoundConfig {
    /// Wall-clock timeout when `wait_til_found_seconds` is a positive finite value.
    pub fn timeout(&self) -> Option<std::time::Duration> {
        std::time::Duration::try_from_secs_f64(self.wait_til_found_seconds)
            .ok()
            .filter(|d| !d.is_zero())
    }

    /// Silent poll until found (or timeout).
    pub fn wait_until_found_active(&self) -> bool {
        self.repeat_mode == RepeatMode::WaitUntilFound && self.timeout().is_some()
    }

    /// Silent poll while found (or timeout).
    pub fn wait_while_found_active(&self) -> bool {
        self.repeat_mode == RepeatMode::WaitWhileFound && self.timeout().is_some()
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

    pub fn effective_interval_ms(&self, default_ms: i32) -> i32 {
        if self.wait_til_found_interval_ms > 0 {
            self.wait_til_found_interval_ms
        } else {
            default_ms
        }
    }

    /// Max iterations for repeat modes (default 100 when unset).
    pub fn effective_max_iterations(&self) -> i32 {
        if self.max_iterations > 0 {
            self.max_iterations
        } else {
            100
        }
    }

    /// Milliseconds between captures when this config polls.
    ///
    /// `None` for a single capture: [`RepeatMode::Once`], or a wait mode whose
    /// timeout is zero. Wait modes use `min(interval, timeout)`, matching the
    /// shell (a timeout of 100 ms or less recaptures after the timeout, and a
    /// longer wait caps its interval to the timeout). Repeat modes sleep the
    /// interval; the timeout only ends the loop.
    pub fn capture_gap_ms(&self, default_interval_ms: i32) -> Option<i32> {
        let interval = self.effective_interval_ms(default_interval_ms).max(1);
        if self.wait_until_found_active() || self.wait_while_found_active() {
            let timeout_ms = self
                .timeout()
                .expect("active wait has a timeout")
                .as_millis()
                .min(i32::MAX as u128) as i32;
            Some(interval.min(timeout_ms.max(1)))
        } else if self.is_repeat_while_found() || self.is_repeat_until_found() {
            Some(interval)
        } else {
            None
        }
    }

    /// True when the first capture gap is shorter than an accessibility screenshot allows,
    /// using the Android default poll interval.
    pub fn needs_fast_capture(&self) -> bool {
        self.capture_gap_ms(ANDROID_POLL_INTERVAL_MS)
            .is_some_and(|gap| gap < SCREENSHOT_MIN_GAP_MS)
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CoordinateOutputs {
    #[serde(
        rename = "outputxvariable",
        default = "default_found_x",
        skip_serializing_if = "is_default_found_x"
    )]
    pub output_x_variable: String,
    #[serde(
        rename = "outputyvariable",
        default = "default_found_y",
        skip_serializing_if = "is_default_found_y"
    )]
    pub output_y_variable: String,
}

impl CoordinateOutputs {
    pub fn defaults() -> Self {
        Self {
            output_x_variable: "foundX".into(),
            output_y_variable: "foundY".into(),
        }
    }
}

pub(crate) fn is_default_match_method(v: &MatchMethod) -> bool {
    *v == MatchMethod::CcoeffNormed
}

pub(crate) fn is_default_plane_flip(v: &crate::PlaneFlip) -> bool {
    *v == crate::PlaneFlip::None
}

fn is_default_match_grouping(v: &MatchGrouping) -> bool {
    *v == MatchGrouping::Row
}

pub(crate) fn is_default_item_sort_by(v: &ItemSortBy) -> bool {
    *v == ItemSortBy::Name
}

pub(crate) fn is_default_item_sort_then(v: &ItemSortThen) -> bool {
    *v == ItemSortThen::NameAsc
}

fn is_default_nav_select_device(v: &NavSelectDevice) -> bool {
    *v == NavSelectDevice::Mouse
}

fn is_default_mouse_button(v: &MouseButton) -> bool {
    *v == MouseButton::Left
}

/// Optional match-order fields present in newer `~/.sqyre` data.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct MatchOrder {
    #[serde(default, skip_serializing_if = "is_default_match_grouping")]
    pub grouping: MatchGrouping,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub horizontal: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub vertical: String,
}

/// Boxed payload for [`ActionKind::ImageSearch`].
#[derive(Debug, Clone, PartialEq)]
pub struct ImageSearchData {
    pub name: String,
    pub targets: Vec<String>,
    /// Catalog item tags: every item with any of these tags is searched
    /// (union with [`Self::targets`], resolved at run time).
    pub target_tags: Vec<String>,
    pub search_area: CoordinateRef,
    pub tolerance: f64,
    pub blur: i32,
    /// Percent of the search crop used for matching (`100` = full resolution).
    pub match_scale_percent: i32,
    pub match_method: MatchMethod,
    /// Mirror the template before matching (`None` = upright as stored).
    pub plane_flip: crate::PlaneFlip,
    /// Primary order for matching items and for the Items grid display.
    pub sort_by: ItemSortBy,
    /// Within-group order after [`Self::sort_by`].
    pub sort_then: ItemSortThen,
    /// Tag priority when sort_by is Tags.
    pub tag_priority: Vec<String>,
    pub detection: DetectionBranch,
}

impl Default for ImageSearchData {
    fn default() -> Self {
        Self {
            name: String::new(),
            targets: Vec::new(),
            target_tags: Vec::new(),
            search_area: CoordinateRef::default(),
            tolerance: 0.0,
            blur: 0,
            match_scale_percent: DEFAULT_MATCH_SCALE_PERCENT,
            match_method: MatchMethod::default(),
            plane_flip: crate::PlaneFlip::default(),
            sort_by: ItemSortBy::default(),
            sort_then: ItemSortThen::default(),
            tag_priority: Vec::new(),
            detection: DetectionBranch::default(),
        }
    }
}

/// Boxed payload for [`ActionKind::Ocr`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OcrData {
    pub name: String,
    pub target: String,
    pub search_area: CoordinateRef,
    pub output_variable: String,
    /// How recognized text must relate to [`Self::target`].
    pub match_mode: crate::OcrMatchMode,
    /// Match letter-for-letter casing instead of folding to lowercase.
    pub case_sensitive: bool,
    pub blur: i32,
    pub min_threshold: i32,
    pub resize: f64,
    pub grayscale: bool,
    pub threshold_otsu: bool,
    pub threshold_invert: bool,
    pub detection: DetectionBranch,
}

/// Boxed payload for [`ActionKind::FindPixel`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FindPixelData {
    pub name: String,
    pub search_area: CoordinateRef,
    pub target_color: String,
    pub color_tolerance: i32,
    pub detection: DetectionBranch,
}

/// Shared wait / coords / branch fields for ImageSearch, OCR, and FindPixel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DetectionBranch {
    #[serde(flatten)]
    pub wait: WaitTilFoundConfig,
    #[serde(flatten)]
    pub coords: CoordinateOutputs,
    #[serde(flatten)]
    pub order: MatchOrder,
    /// Children run once per match (the "then" branch).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subactions: Vec<Action>,
    /// Children run when nothing matched (the "else" branch).
    #[serde(rename = "elseactions", default, skip_serializing_if = "Vec::is_empty")]
    pub else_actions: Vec<Action>,
}

impl Default for DetectionBranch {
    fn default() -> Self {
        Self {
            wait: WaitTilFoundConfig::default(),
            coords: CoordinateOutputs::defaults(),
            order: MatchOrder::default(),
            subactions: Vec::new(),
            else_actions: Vec::new(),
        }
    }
}

/// Shared name / match / clauses for While and Conditional.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ConditionBlock {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(rename = "match", default)]
    pub match_mode: MatchMode,
    #[serde(default = "default_clauses")]
    pub clauses: Vec<ConditionClause>,
}

fn default_clauses() -> Vec<ConditionClause> {
    vec![ConditionClause::default()]
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ListColumn {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    #[serde(
        rename = "outputvar",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub output_var: String,
    #[serde(rename = "isfile", default, skip_serializing_if = "is_false")]
    pub is_file: bool,
    #[serde(rename = "skipblanklines", default, skip_serializing_if = "is_false")]
    pub skip_blank_lines: bool,
}

/// One name/value pair inside [`ActionKind::SetVariable`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct VariableAssignment {
    #[serde(
        rename = "variablename",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub variable_name: String,
    #[serde(default)]
    pub value: ScalarValue,
}

impl VariableAssignment {
    pub fn new(name: impl Into<String>, value: ScalarValue) -> Self {
        Self {
            variable_name: name.into(),
            value,
        }
    }
}

crate::string_enum! {
    /// Catalog model (or free text) a [`PromptQuestion`] asks for at run time.
    pub enum PromptQuestionKind {
        #[default]
        Text = "text",
        Point = "point",
        SearchArea = "searcharea",
        Item = "item",
        Atlas = "atlas",
    }
}

impl PromptQuestionKind {
    pub fn ui_label(self) -> &'static str {
        match self {
            Self::Text => "Text",
            Self::Point => "Point",
            Self::SearchArea => "Search area",
            Self::Item => "Items",
            Self::Atlas => "Atlas",
        }
    }
}

/// One question inside [`ActionKind::Prompt`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PromptQuestion {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(
        rename = "variablename",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub variable_name: String,
    #[serde(default)]
    pub kind: PromptQuestionKind,
}

fn default_prompt_questions() -> Vec<PromptQuestion> {
    vec![PromptQuestion::default()]
}

fn default_assignments() -> Vec<VariableAssignment> {
    vec![VariableAssignment::default()]
}

/// Built-in navigation chords for [`ActionKind::NavigateSelect`].
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct NavChords {
    #[serde(rename = "chordup", default, skip_serializing_if = "Vec::is_empty")]
    pub up: Vec<String>,
    #[serde(rename = "chorddown", default, skip_serializing_if = "Vec::is_empty")]
    pub down: Vec<String>,
    #[serde(rename = "chordleft", default, skip_serializing_if = "Vec::is_empty")]
    pub left: Vec<String>,
    #[serde(rename = "chordright", default, skip_serializing_if = "Vec::is_empty")]
    pub right: Vec<String>,
    #[serde(rename = "chordselect", default, skip_serializing_if = "Vec::is_empty")]
    pub select: Vec<String>,
    #[serde(rename = "chordback", default, skip_serializing_if = "Vec::is_empty")]
    pub back: Vec<String>,
}

impl NavChords {
    pub fn blank_defaults() -> Self {
        Self {
            up: vec!["up".into()],
            down: vec!["down".into()],
            left: vec!["left".into()],
            right: vec!["right".into()],
            select: vec!["enter".into()],
            back: vec!["backspace".into()],
        }
    }
}

/// Behavior flags for Navigate Select.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NavOptions {
    #[serde(
        rename = "wrapedges",
        default = "default_true",
        skip_serializing_if = "is_true"
    )]
    pub wrap_edges: bool,
    #[serde(
        rename = "movecursorwithnav",
        default = "default_true",
        skip_serializing_if = "is_true"
    )]
    pub move_cursor_with_nav: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub smooth: bool,
    #[serde(rename = "passthrough", default, skip_serializing_if = "is_false")]
    pub pass_through: bool,
    #[serde(rename = "holdrepeat", default, skip_serializing_if = "is_false")]
    pub hold_repeat: bool,
}

impl Default for NavOptions {
    fn default() -> Self {
        Self {
            wrap_edges: true,
            move_cursor_with_nav: true,
            smooth: false,
            pass_through: false,
            hold_repeat: false,
        }
    }
}

/// Press performed when the Select chord fires.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct NavSelectAction {
    #[serde(
        rename = "selectdevice",
        default,
        skip_serializing_if = "is_default_nav_select_device"
    )]
    pub device: NavSelectDevice,
    #[serde(
        rename = "selectbutton",
        default,
        skip_serializing_if = "is_default_mouse_button"
    )]
    pub button: MouseButton,
    #[serde(
        rename = "selectkey",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub key: String,
    #[serde(rename = "selectpressmode", default)]
    pub press_mode: NavPressMode,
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
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct NavInputs {
    #[serde(rename = "inatlas", default, skip_serializing_if = "String::is_empty")]
    pub atlas: String,
    #[serde(rename = "inrow", default, skip_serializing_if = "String::is_empty")]
    pub row: String,
    #[serde(rename = "incol", default, skip_serializing_if = "String::is_empty")]
    pub col: String,
    /// Starting Collection within the atlas (optional).
    #[serde(
        rename = "incollection",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub collection: String,
}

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
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct NavOutputs {
    #[serde(
        rename = "outputref",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub output_ref: String,
    #[serde(
        rename = "outputatlas",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub output_atlas: String,
    #[serde(
        rename = "outputrow",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub output_row: String,
    #[serde(
        rename = "outputcol",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub output_col: String,
    /// Current Collection within the atlas.
    #[serde(
        rename = "outputcollection",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub output_collection: String,
}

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

/// Boxed payload for [`ActionKind::NavigateSelect`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NavigateSelectData {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub program: String,
    /// Atlas name within the program.
    #[serde(rename = "atlas", default, skip_serializing_if = "String::is_empty")]
    pub atlas: String,
    #[serde(flatten)]
    pub chords: NavChords,
    #[serde(flatten)]
    pub options: NavOptions,
    #[serde(flatten)]
    pub select: NavSelectAction,
    #[serde(flatten)]
    pub inputs: NavInputs,
    #[serde(flatten)]
    pub outputs: NavOutputs,
    /// Direct children should be [`ActionKind::NavigateKey`] branches.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subactions: Vec<Action>,
}

impl Default for NavigateSelectData {
    fn default() -> Self {
        Self {
            program: String::new(),
            atlas: String::new(),
            chords: NavChords::blank_defaults(),
            options: NavOptions::default(),
            select: NavSelectAction::default(),
            inputs: NavInputs::blank_defaults(),
            outputs: NavOutputs::blank_defaults(),
            subactions: Vec::new(),
        }
    }
}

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

/// All ForEachCell runtime builtins (catalog / reserved-name checks).
pub const FOREACH_CELL_BUILTIN_VARS: &[&str] = &[
    FOREACH_CELL_BUILTIN_X,
    FOREACH_CELL_BUILTIN_Y,
    FOREACH_CELL_BUILTIN_ROW,
    FOREACH_CELL_BUILTIN_COL,
    FOREACH_CELL_BUILTIN_COUNT,
    FOREACH_CELL_BUILTIN_LEFT,
    FOREACH_CELL_BUILTIN_TOP,
    FOREACH_CELL_BUILTIN_RIGHT,
    FOREACH_CELL_BUILTIN_BOTTOM,
];

/// `General~<name>` ref for a seeded well-known point or search area ([`GENERAL_PROGRAM`]).
fn general_entity_ref(name: &str) -> CoordinateRef {
    CoordinateRef(format!("{GENERAL_PROGRAM}{PROGRAM_DELIMITER}{name}"))
}

/// Starter child for actions that produce screen coordinates: follow each
/// hit / cell with the cursor ([`Move`] to `point`).
fn move_children(point: CoordinateRef) -> Vec<Action> {
    vec![Action::new(ActionKind::Move {
        point,
        smooth: true,
        smooth_low: DEFAULT_SMOOTH_LOW,
        smooth_high: DEFAULT_SMOOTH_HIGH,
        smooth_delay_ms: DEFAULT_SMOOTH_DELAY_MS,
    })]
}

/// Detection branch whose child moves to each hit ([`IMAGE_SEARCH_REFERENCE`]).
fn detection_with_move() -> DetectionBranch {
    DetectionBranch {
        subactions: move_children(general_entity_ref(IMAGE_SEARCH_REFERENCE)),
        ..DetectionBranch::default()
    }
}

/// Default [`ActionKind`] for each type (Add Action / taxonomy blanks).
fn blank_kind(action_type: ActionType) -> ActionKind {
    match action_type {
        ActionType::Move => ActionKind::Move {
            point: CoordinateRef::default(),
            smooth: true,
            smooth_low: DEFAULT_SMOOTH_LOW,
            smooth_high: DEFAULT_SMOOTH_HIGH,
            smooth_delay_ms: DEFAULT_SMOOTH_DELAY_MS,
        },
        ActionType::Click => ActionKind::Click {
            button: MouseButton::Left,
            state: PressState::Tap,
        },
        ActionType::Key => ActionKind::Key {
            key: "ctrl".into(),
            state: PressState::Tap,
        },
        ActionType::Type => ActionKind::Type {
            text: String::new(),
            delay_ms: 0,
        },
        ActionType::Wait => ActionKind::timed_wait(ScalarValue::Int(DEFAULT_WAIT_TIME_MS)),
        ActionType::Prompt => ActionKind::Prompt {
            message: String::new(),
            questions: default_prompt_questions(),
        },
        ActionType::FocusWindow => ActionKind::FocusWindow {
            process_path: String::new(),
            window_title: String::new(),
            previous: false,
        },
        ActionType::RunMacro => ActionKind::RunMacro {
            macro_name: String::new(),
        },
        ActionType::Conditional => ActionKind::Conditional {
            condition: ConditionBlock::default(),
            subactions: Vec::new(),
            else_actions: Vec::new(),
        },
        ActionType::Loop => ActionKind::Loop {
            name: String::new(),
            count: ScalarValue::Int(1),
            subactions: Vec::new(),
        },
        ActionType::While => ActionKind::While {
            condition: ConditionBlock::default(),
            max_iterations: 0,
            subactions: Vec::new(),
        },
        ActionType::LoopJump => ActionKind::LoopJump {
            mode: LoopJumpMode::Break,
        },
        ActionType::ImageSearch => ActionKind::ImageSearch(Box::new(ImageSearchData {
            tolerance: 0.95,
            blur: 5,
            match_scale_percent: DEFAULT_MATCH_SCALE_PERCENT,
            match_method: MatchMethod::CcoeffNormed,
            search_area: general_entity_ref(DEFAULT_SEARCH_AREA),
            detection: detection_with_move(),
            ..Default::default()
        })),
        ActionType::Ocr => ActionKind::Ocr(Box::new(OcrData {
            target: "template".into(),
            resize: 1.0,
            search_area: general_entity_ref(DEFAULT_SEARCH_AREA),
            detection: detection_with_move(),
            ..Default::default()
        })),
        ActionType::FindPixel => ActionKind::FindPixel(Box::new(FindPixelData {
            target_color: "ffffff".into(),
            search_area: general_entity_ref(DEFAULT_SEARCH_AREA),
            detection: detection_with_move(),
            ..Default::default()
        })),
        ActionType::SetVariable => ActionKind::SetVariable {
            assignments: vec![VariableAssignment::default()],
        },
        ActionType::ForEachRow => ActionKind::ForEachRow {
            name: String::new(),
            sources: vec![ListColumn::default()],
            start_row: ScalarValue::Int(1),
            end_row: ScalarValue::Null,
            subactions: Vec::new(),
        },
        ActionType::ForEachCell => ActionKind::ForEachCell {
            name: String::new(),
            cells: CoordinateRef::default(),
            subactions: move_children(general_entity_ref(CELL_COORDINATES)),
        },
        ActionType::SaveVariable => ActionKind::SaveVariable {
            variable_name: String::new(),
            destination: String::new(),
            append: false,
            append_newline: false,
        },
        ActionType::NavigateSelect => ActionKind::NavigateSelect(Box::default()),
        ActionType::NavigateKey => ActionKind::NavigateKey {
            name: String::new(),
            chord: Vec::new(),
            exit: false,
            subactions: Vec::new(),
        },
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ActionKind {
    Loop {
        name: String,
        count: ScalarValue,
        subactions: Vec<Action>,
    },
    While {
        condition: ConditionBlock,
        max_iterations: i32,
        subactions: Vec<Action>,
    },
    Conditional {
        condition: ConditionBlock,
        subactions: Vec<Action>,
        else_actions: Vec<Action>,
    },
    ImageSearch(Box<ImageSearchData>),
    Ocr(Box<OcrData>),
    FindPixel(Box<FindPixelData>),
    ForEachRow {
        name: String,
        sources: Vec<ListColumn>,
        start_row: ScalarValue,
        end_row: ScalarValue,
        subactions: Vec<Action>,
    },
    /// Runs nested actions once per selected search-area cell.
    ForEachCell {
        name: String,
        /// Search-area cell selection (`Program~Name@r1,c1-r2,c2` or `@r,c+r,c`).
        cells: CoordinateRef,
        subactions: Vec<Action>,
    },
    Wait {
        mode: WaitMode,
        time: ScalarValue,
        message: String,
        continue_key: Vec<String>,
        pass_through: bool,
    },
    /// Ask the user for catalog models / text; answers are written to variables.
    Prompt {
        message: String,
        questions: Vec<PromptQuestion>,
    },
    Move {
        point: CoordinateRef,
        smooth: bool,
        smooth_low: f64,
        smooth_high: f64,
        smooth_delay_ms: i32,
    },
    Click {
        button: MouseButton,
        state: PressState,
    },
    Key {
        key: String,
        state: PressState,
    },
    Type {
        text: String,
        delay_ms: i32,
    },
    SetVariable {
        assignments: Vec<VariableAssignment>,
    },
    SaveVariable {
        variable_name: String,
        destination: String,
        append: bool,
        append_newline: bool,
    },
    FocusWindow {
        process_path: String,
        window_title: String,
        /// Focus the window that held focus before the run's last Focus Window
        /// instead of `process_path` / `window_title` (kept so the toggle can flip back).
        previous: bool,
    },
    RunMacro {
        macro_name: String,
    },
    /// Interactive grid navigator. Built-in chords move / select / back; each
    /// [`NavigateKey`] child is a user-defined chord that runs its branch.
    NavigateSelect(Box<NavigateSelectData>),
    /// User-defined key branch under [`ActionKind::NavigateSelect`].
    NavigateKey {
        name: String,
        chord: Vec<String>,
        /// When true, leave the parent Navigate Select after children finish.
        exit: bool,
        subactions: Vec<Action>,
    },
    LoopJump {
        mode: LoopJumpMode,
    },
}

impl ActionKind {
    /// Default instance of `action_type` (what Add Action inserts).
    pub fn blank(action_type: ActionType) -> Self {
        blank_kind(action_type)
    }

    /// Timed wait; continue-key fields stay empty.
    pub fn timed_wait(time: ScalarValue) -> Self {
        Self::Wait {
            mode: WaitMode::Timed,
            time,
            message: String::new(),
            continue_key: Vec::new(),
            pass_through: false,
        }
    }

    /// Wait until the continue chord is pressed (former Pause).
    pub fn continue_key_wait(
        message: impl Into<String>,
        continue_key: Vec<String>,
        pass_through: bool,
    ) -> Self {
        Self::Wait {
            mode: WaitMode::ContinueKey,
            time: ScalarValue::Int(DEFAULT_WAIT_TIME_MS),
            message: message.into(),
            continue_key,
            pass_through,
        }
    }

    // `type_key` is generated in `wire_keys` from the wire-key registry.

    pub fn is_branch(&self) -> bool {
        matches!(
            self,
            Self::Loop { .. }
                | Self::While { .. }
                | Self::Conditional { .. }
                | Self::ImageSearch(_)
                | Self::Ocr(_)
                | Self::FindPixel(_)
                | Self::ForEachRow { .. }
                | Self::ForEachCell { .. }
                | Self::NavigateSelect(_)
                | Self::NavigateKey { .. }
        )
    }

    pub fn is_detection(&self) -> bool {
        matches!(
            self,
            Self::ImageSearch(_) | Self::Ocr(_) | Self::FindPixel(_)
        )
    }

    pub fn has_else_folder(&self) -> bool {
        matches!(
            self,
            Self::Conditional { .. } | Self::ImageSearch(_) | Self::Ocr(_) | Self::FindPixel(_)
        )
    }

    pub fn else_actions(&self) -> Option<&[Action]> {
        match self {
            Self::Conditional { else_actions, .. } => Some(else_actions),
            Self::ImageSearch(d) => Some(&d.detection.else_actions),
            Self::Ocr(d) => Some(&d.detection.else_actions),
            Self::FindPixel(d) => Some(&d.detection.else_actions),
            _ => None,
        }
    }

    pub fn else_actions_mut(&mut self) -> Option<&mut Vec<Action>> {
        match self {
            Self::Conditional { else_actions, .. } => Some(else_actions),
            Self::ImageSearch(d) => Some(&mut d.detection.else_actions),
            Self::Ocr(d) => Some(&mut d.detection.else_actions),
            Self::FindPixel(d) => Some(&mut d.detection.else_actions),
            _ => None,
        }
    }

    pub fn detection(&self) -> Option<&DetectionBranch> {
        match self {
            Self::ImageSearch(d) => Some(&d.detection),
            Self::Ocr(d) => Some(&d.detection),
            Self::FindPixel(d) => Some(&d.detection),
            _ => None,
        }
    }

    pub fn detection_mut(&mut self) -> Option<&mut DetectionBranch> {
        match self {
            Self::ImageSearch(d) => Some(&mut d.detection),
            Self::Ocr(d) => Some(&mut d.detection),
            Self::FindPixel(d) => Some(&mut d.detection),
            _ => None,
        }
    }

    pub fn children(&self) -> &[Action] {
        match self {
            Self::Loop { subactions, .. }
            | Self::While { subactions, .. }
            | Self::Conditional { subactions, .. }
            | Self::ForEachRow { subactions, .. }
            | Self::ForEachCell { subactions, .. }
            | Self::NavigateKey { subactions, .. } => subactions,
            Self::ImageSearch(d) => &d.detection.subactions,
            Self::Ocr(d) => &d.detection.subactions,
            Self::FindPixel(d) => &d.detection.subactions,
            Self::NavigateSelect(data) => &data.subactions,
            _ => &[],
        }
    }

    pub fn children_mut(&mut self) -> Option<&mut Vec<Action>> {
        match self {
            Self::Loop { subactions, .. }
            | Self::While { subactions, .. }
            | Self::Conditional { subactions, .. }
            | Self::ForEachRow { subactions, .. }
            | Self::ForEachCell { subactions, .. }
            | Self::NavigateKey { subactions, .. } => Some(subactions),
            Self::ImageSearch(d) => Some(&mut d.detection.subactions),
            Self::Ocr(d) => Some(&mut d.detection.subactions),
            Self::FindPixel(d) => Some(&mut d.detection.subactions),
            Self::NavigateSelect(data) => Some(&mut data.subactions),
            _ => None,
        }
    }

    pub fn display_name(&self) -> String {
        let label = self.action_type().label();
        match self {
            Self::Loop { name, .. }
            | Self::ForEachRow { name, .. }
            | Self::ForEachCell { name, .. } => named_branch_label(label, name),
            Self::ImageSearch(d) => named_branch_label(label, &d.name),
            Self::Ocr(d) => named_branch_label(label, &d.name),
            Self::FindPixel(d) => named_branch_label(label, &d.name),
            Self::While { condition, .. } | Self::Conditional { condition, .. } => {
                named_branch_label(label, &condition.name)
            }
            Self::NavigateKey { name, chord, .. } => {
                let chord_s = if chord.is_empty() {
                    "…".to_string()
                } else {
                    chord.join("+")
                };
                if name.trim().is_empty() {
                    format!("{label} [{chord_s}]")
                } else {
                    format!("{label}: {name} [{chord_s}]")
                }
            }
            Self::Wait {
                mode: WaitMode::Timed,
                time,
                ..
            } => format!("Wait {}", time.as_display()),
            Self::Wait {
                mode: WaitMode::ContinueKey,
                message,
                ..
            } => {
                if message.trim().is_empty() {
                    "Wait for key".into()
                } else {
                    format!("Wait: {message}")
                }
            }
            Self::Prompt { message, questions } => {
                let n = questions.len();
                if message.trim().is_empty() {
                    format!("Prompt ({n})")
                } else {
                    format!("Prompt: {message}")
                }
            }
            Self::Move { point, .. } => format!("Move {}", point.display_label()),
            Self::Click { button, state } => {
                format!("Click {button} {state}")
            }
            Self::Key { key, state } => {
                format!("Key {key} {state}")
            }
            Self::Type { text, .. } => format!("Type {text}"),
            Self::SetVariable { assignments } => {
                let names: Vec<&str> = assignments
                    .iter()
                    .map(|a| a.variable_name.as_str())
                    .filter(|n| !n.is_empty())
                    .collect();
                if names.is_empty() {
                    label.to_string()
                } else {
                    format!("Set {}", names.join(", "))
                }
            }
            Self::SaveVariable {
                variable_name,
                destination,
                ..
            } => format!("Save {variable_name} → {destination}"),
            Self::FocusWindow { previous: true, .. } => "Focus previous window".into(),
            Self::FocusWindow { window_title, .. } => {
                if window_title.trim().is_empty() {
                    "Focus window".into()
                } else {
                    format!("Focus {window_title}")
                }
            }
            Self::RunMacro { macro_name } => format!("Run {macro_name}"),
            Self::NavigateSelect(data) => {
                if data.program.is_empty() && data.atlas.is_empty() {
                    label.to_string()
                } else {
                    format!("{label}: {} · {}", data.program, data.atlas)
                }
            }
            Self::LoopJump { mode } => match mode {
                LoopJumpMode::Break => "Break".into(),
                LoopJumpMode::Continue => "Continue".into(),
            },
        }
    }
}

fn named_branch_label(label: &str, name: &str) -> String {
    if name.trim().is_empty() || name == "root" {
        label.to_string()
    } else {
        format!("{label}: {name}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DEFAULT_WAIT_TIME_MS;

    fn kind(key: &str) -> ActionKind {
        ActionKind::blank(ActionType::from_key(key).unwrap_or_else(|| panic!("no type {key}")))
    }

    const BRANCH_KEYS: &[&str] = &[
        "loop",
        "while",
        "conditional",
        "imagesearch",
        "ocr",
        "findpixel",
        "foreachrow",
        "foreachcell",
        "navigateselect",
        "navigatekey",
    ];

    const LEAF_KEYS: &[&str] = &[
        "wait",
        "prompt",
        "move",
        "click",
        "key",
        "type",
        "setvariable",
        "savevariable",
        "focuswindow",
        "runmacro",
        "loopjump",
    ];

    #[test]
    fn is_branch_matches_branch_kinds_only() {
        for key in BRANCH_KEYS {
            assert!(kind(key).is_branch(), "{key}");
        }
        for key in LEAF_KEYS {
            assert!(!kind(key).is_branch(), "{key}");
        }
    }

    #[test]
    fn detection_flags_only_searches() {
        for key in ["imagesearch", "ocr", "findpixel"] {
            let mut k = kind(key);
            assert!(k.is_detection(), "{key}");
            assert!(k.has_else_folder(), "{key}");
            assert!(k.detection().is_some(), "{key}");
            assert!(k.detection_mut().is_some(), "{key}");
            assert!(k.else_actions().is_some(), "{key}");
            assert!(k.else_actions_mut().is_some(), "{key}");
        }
        for key in ["conditional", "loop", "while", "wait"] {
            let mut k = kind(key);
            assert!(!k.is_detection(), "{key}");
            assert!(k.detection().is_none(), "{key}");
            assert!(k.detection_mut().is_none(), "{key}");
        }
        // Conditional is not a detection but still exposes an else folder.
        let conditional = kind("conditional");
        assert!(!conditional.is_detection());
        assert!(conditional.has_else_folder());
        assert!(conditional.else_actions().is_some());
        assert!(!kind("loop").has_else_folder());
        assert!(kind("loop").else_actions().is_none());
        assert!(kind("wait").else_actions_mut().is_none());
    }

    #[test]
    fn else_folder_hidden_until_enabled_and_disable_keeps_children() {
        let mut action = Action::new(kind("conditional"));
        assert!(!action.disabled);
        assert!(!action.else_folder_visible());
        assert!(action.enable_else_folder());
        assert!(action.else_folder_visible());
        assert!(!action.enable_else_folder());
        action
            .else_children_mut()
            .unwrap()
            .push(crate::test_action(kind("wait")));
        assert!(action.disable_else_folder());
        assert!(!action.else_folder_visible());
        assert_eq!(action.else_children().unwrap().len(), 1);
        assert!(!action.disable_else_folder());

        let mut legacy = Action::new(kind("conditional"));
        legacy
            .else_children_mut()
            .unwrap()
            .push(crate::test_action(kind("wait")));
        assert!(legacy.else_enabled.is_none());
        assert!(legacy.else_folder_visible());
        assert!(!Action::new(kind("wait")).else_folder_visible());
        assert!(!Action::new(kind("loop")).enable_else_folder());
    }

    #[test]
    fn else_actions_mut_writes_into_kind() {
        let mut k = kind("conditional");
        k.else_actions_mut()
            .unwrap()
            .push(crate::test_action(kind("wait")));
        assert_eq!(k.else_actions().unwrap().len(), 1);

        let mut search = kind("findpixel");
        search
            .else_actions_mut()
            .unwrap()
            .push(crate::test_action(kind("wait")));
        assert_eq!(search.else_actions().unwrap().len(), 1);
    }

    #[test]
    fn children_accessors_cover_each_container() {
        // Subactions containers (blanks may seed children, e.g. ForEachCell).
        for key in [
            "loop",
            "while",
            "conditional",
            "foreachrow",
            "foreachcell",
            "navigatekey",
        ] {
            let mut k = kind(key);
            let before = k.children().len();
            k.children_mut()
                .unwrap_or_else(|| panic!("{key} children_mut"))
                .push(crate::test_action(kind("wait")));
            assert_eq!(k.children().len(), before + 1, "{key}");
        }
        // Detection-backed containers.
        for key in ["imagesearch", "ocr", "findpixel"] {
            let mut k = kind(key);
            let before = k.children().len();
            k.children_mut()
                .unwrap_or_else(|| panic!("{key} children_mut"))
                .push(crate::test_action(kind("wait")));
            assert_eq!(k.children().len(), before + 1, "{key}");
        }
        // NavigateSelect children live on the boxed data.
        let mut nav = kind("navigateselect");
        nav.children_mut()
            .unwrap()
            .push(crate::test_action(kind("wait")));
        assert_eq!(nav.children().len(), 1);
        // Leaf kinds expose no children.
        let mut wait = kind("wait");
        assert!(wait.children().is_empty());
        assert!(wait.children_mut().is_none());
    }

    #[test]
    fn display_name_navigate_key_variants() {
        let named = ActionKind::NavigateKey {
            name: "Inspect".into(),
            chord: vec!["ctrl".into(), "i".into()],
            exit: false,
            subactions: Vec::new(),
        };
        assert!(named.display_name().contains("Inspect [ctrl+i]"));

        let unnamed = ActionKind::NavigateKey {
            name: String::new(),
            chord: vec!["f9".into()],
            exit: false,
            subactions: Vec::new(),
        };
        assert!(unnamed.display_name().ends_with("[f9]"));
        assert!(!unnamed.display_name().contains(':'));

        let no_chord = ActionKind::NavigateKey {
            name: "X".into(),
            chord: Vec::new(),
            exit: false,
            subactions: Vec::new(),
        };
        assert!(no_chord.display_name().contains('…'));
    }

    #[test]
    fn display_name_leaf_kinds() {
        assert_eq!(
            kind("wait").display_name(),
            format!(
                "Wait {}",
                ScalarValue::Int(DEFAULT_WAIT_TIME_MS).as_display()
            )
        );
        let click = kind("click").display_name();
        assert!(click.starts_with("Click "), "{click}");
        let key = kind("key").display_name();
        assert!(key.starts_with("Key "), "{key}");
        assert_eq!(
            ActionKind::FocusWindow {
                process_path: String::new(),
                window_title: String::new(),
                previous: true,
            }
            .display_name(),
            "Focus previous window"
        );
        assert_eq!(
            ActionKind::FocusWindow {
                process_path: String::new(),
                window_title: "Game".into(),
                previous: false,
            }
            .display_name(),
            "Focus Game"
        );
        assert_eq!(
            ActionKind::FocusWindow {
                process_path: String::new(),
                window_title: String::new(),
                previous: false,
            }
            .display_name(),
            "Focus window"
        );
        let run = kind("runmacro").display_name();
        assert!(run.starts_with("Run "), "{run}");
        assert_eq!(
            ActionKind::LoopJump {
                mode: LoopJumpMode::Break
            }
            .display_name(),
            "Break"
        );
        assert_eq!(
            ActionKind::LoopJump {
                mode: LoopJumpMode::Continue
            }
            .display_name(),
            "Continue"
        );
        // Continue-key wait with/without message.
        assert_eq!(
            ActionKind::continue_key_wait("", Vec::new(), false).display_name(),
            "Wait for key"
        );
        assert_eq!(
            ActionKind::continue_key_wait("check map", Vec::new(), false).display_name(),
            "Wait: check map"
        );
        // SetVariable lists assigned names, falls back to the bare label.
        assert!(!kind("setvariable").display_name().contains("Set ,"));
        assert_eq!(
            ActionKind::SetVariable {
                assignments: vec![VariableAssignment {
                    variable_name: "score".into(),
                    value: ScalarValue::Int(1),
                }]
            }
            .display_name(),
            "Set score"
        );
    }

    #[test]
    fn display_name_named_branches() {
        // Empty name → bare label; named → "Label: name".
        let bare = kind("loop").display_name();
        assert!(!bare.contains(':'), "{bare}");
        let named = ActionKind::Loop {
            name: "farm".into(),
            count: ScalarValue::Int(3),
            subactions: Vec::new(),
        }
        .display_name();
        assert!(named.ends_with(": farm"), "{named}");

        // While/Conditional label from the condition name.
        let cond = ActionKind::Conditional {
            condition: ConditionBlock {
                name: "hp low".into(),
                ..Default::default()
            },
            subactions: Vec::new(),
            else_actions: Vec::new(),
        }
        .display_name();
        assert!(cond.ends_with(": hp low"), "{cond}");

        // NavigateSelect shows program · atlas when set.
        let nav = ActionKind::NavigateSelect(Box::new(NavigateSelectData {
            program: "Game".into(),
            atlas: "inv".into(),
            ..Default::default()
        }))
        .display_name();
        assert!(nav.ends_with(": Game · inv"), "{nav}");
        let nav_empty = kind("navigateselect").display_name();
        assert!(!nav_empty.contains('·'), "{nav_empty}");
    }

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

    #[test]
    fn matching_release_pairs_down_key_and_click() {
        let key_down = Action::new(ActionKind::Key {
            key: "shift".into(),
            state: PressState::Down,
        });
        let key_up = key_down.matching_release().expect("key down has release");
        assert_ne!(key_up.id, key_down.id);
        assert_eq!(
            key_up.kind,
            ActionKind::Key {
                key: "shift".into(),
                state: PressState::Up,
            }
        );

        let click_down = Action::new(ActionKind::Click {
            button: MouseButton::Right,
            state: PressState::Down,
        });
        let click_up = click_down
            .matching_release()
            .expect("click down has release");
        assert_eq!(
            click_up.kind,
            ActionKind::Click {
                button: MouseButton::Right,
                state: PressState::Up,
            }
        );

        let tap = Action::new(ActionKind::Key {
            key: "a".into(),
            state: PressState::Tap,
        });
        assert!(tap.matching_release().is_none());
    }

    #[test]
    fn is_press_pair_of_matches_opposite_same_key_or_button() {
        let down = Action::new(ActionKind::Key {
            key: "Ctrl".into(),
            state: PressState::Down,
        });
        let up = Action::new(ActionKind::Key {
            key: "ctrl".into(),
            state: PressState::Up,
        });
        let other_key = Action::new(ActionKind::Key {
            key: "alt".into(),
            state: PressState::Up,
        });
        assert!(down.is_press_pair_of(&up));
        assert!(up.is_press_pair_of(&down));
        assert!(!down.is_press_pair_of(&other_key));
        assert!(!down.is_press_pair_of(&down));

        let click_down = Action::new(ActionKind::Click {
            button: MouseButton::Left,
            state: PressState::Down,
        });
        let click_up = Action::new(ActionKind::Click {
            button: MouseButton::Left,
            state: PressState::Up,
        });
        assert!(click_down.is_press_pair_of(&click_up));
        assert!(!click_down.is_press_pair_of(&down));
    }

    #[test]
    fn condition_operator_strict_rejects_unknown() {
        use std::str::FromStr;
        assert_eq!(
            ConditionOperator::try_parse("=="),
            Some(ConditionOperator::Equals)
        );
        assert_eq!(
            ConditionOperator::try_parse("CONTAINS"),
            Some(ConditionOperator::Contains)
        );
        assert!(ConditionOperator::from_str("nope").is_err());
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
    fn string_enums_parse_aliases_and_defaults() {
        assert!(MouseButton::try_parse("center").is_none());
        assert!(MouseButton::try_parse("CENTER").is_none());
        assert!(MouseButton::try_parse("").is_none());
        assert_eq!(MouseButton::parse("nope"), MouseButton::Left);
        assert!(NavSelectDevice::try_parse("").is_none());
        assert_eq!(
            NavSelectDevice::parse("keyboard"),
            NavSelectDevice::Keyboard
        );
        assert_eq!(MatchMode::parse("any"), MatchMode::Any);
        assert_eq!(
            RepeatMode::parse("repeatwhilefound"),
            RepeatMode::RepeatWhileFound
        );
        assert_eq!(
            RepeatMode::parse("waitwhilefound"),
            RepeatMode::WaitWhileFound
        );
        assert_eq!(
            RepeatMode::parse("repeatuntilfound"),
            RepeatMode::RepeatUntilFound
        );
        assert_eq!(MaskShape::parse("circle"), MaskShape::Circle);
        assert_eq!(format!("{}", MouseButton::Scroll), "scroll");
        assert_eq!(MatchGrouping::parse("column"), MatchGrouping::Column);
        assert_eq!(MatchGrouping::parse(""), MatchGrouping::Row);
        assert_eq!(NavPressMode::parse("hold"), NavPressMode::Hold);
        assert_eq!(NavPressMode::parse("CLICK"), NavPressMode::Click);
    }

    #[test]
    fn string_enums_deserialize_reject_unknown_wire() {
        let err = serde_yaml::from_str::<MouseButton>("bogus").unwrap_err();
        assert!(err.to_string().contains("unknown MouseButton"), "{err}");
        let err = serde_yaml::from_str::<RepeatMode>("not-a-mode").unwrap_err();
        assert!(err.to_string().contains("unknown RepeatMode"), "{err}");
        let err = serde_yaml::from_str::<MatchGrouping>("diagonal").unwrap_err();
        assert!(err.to_string().contains("unknown MatchGrouping"), "{err}");
        let err = serde_yaml::from_str::<NavPressMode>("tap").unwrap_err();
        assert!(err.to_string().contains("unknown NavPressMode"), "{err}");
        let err = serde_yaml::from_str::<NavSelectDevice>("touch").unwrap_err();
        assert!(err.to_string().contains("unknown NavSelectDevice"), "{err}");
        assert!(serde_yaml::from_str::<NavSelectDevice>("\"\"").is_err());
        assert!(serde_yaml::from_str::<MouseButton>("\"\"").is_err());
        assert!(serde_yaml::from_str::<MouseButton>("center").is_err());
        assert!(serde_yaml::from_str::<MouseButton>("\"center\"").is_err());
        let select: NavSelectAction = serde_yaml::from_str("{}").unwrap();
        assert_eq!(select.device, NavSelectDevice::Mouse);
        assert_eq!(select.button, MouseButton::Left);
    }

    #[test]
    fn action_id_deserialize_rejects_malformed_uuid_instead_of_reminting() {
        let err = serde_yaml::from_str::<ActionId>("\"not-a-uuid\"").unwrap_err();
        assert!(err.to_string().contains("invalid action id"), "{err}");
    }

    #[test]
    fn action_id_deserialize_accepts_valid_uuid() {
        let id = ActionId::new();
        let yaml = format!("\"{id}\"");
        let decoded: ActionId = serde_yaml::from_str(&yaml).unwrap();
        assert_eq!(decoded, id);
    }

    #[test]
    fn omitted_wait_time_defaults_to_one_second() {
        let action: Action = serde_yaml::from_str("type: wait").unwrap();
        match action.kind {
            ActionKind::Wait { mode, time, .. } => {
                assert_eq!(mode, WaitMode::Timed);
                assert_eq!(time, ScalarValue::Int(DEFAULT_WAIT_TIME_MS));
            }
            other => panic!("expected Wait, got {other:?}"),
        }
    }

    #[test]
    fn action_with_malformed_uid_fails_to_decode() {
        let yaml = r#"
uid: "not-a-uuid"
type: wait
time: 1
"#;
        let err = serde_yaml::from_str::<Action>(yaml).unwrap_err();
        assert!(err.to_string().contains("invalid action id"), "{err}");
    }

    #[test]
    fn root_loop_is_named_root() {
        let root = root_loop(vec![]);
        match &root.kind {
            ActionKind::Loop { name, .. } => assert_eq!(name, "root"),
            _ => panic!("expected loop"),
        }
        assert!(root.id.is_root());
    }

    #[test]
    fn wait_timeout_accepts_fractional_seconds() {
        let mut wait = WaitTilFoundConfig {
            repeat_mode: RepeatMode::WaitUntilFound,
            wait_til_found_seconds: 0.5,
            ..Default::default()
        };
        assert_eq!(wait.timeout(), Some(std::time::Duration::from_millis(500)));
        assert!(wait.wait_until_found_active());
        wait.wait_til_found_seconds = 0.0;
        assert!(wait.timeout().is_none());
        assert!(!wait.wait_until_found_active());
        assert!(wait.capture_gap_ms(ANDROID_POLL_INTERVAL_MS).is_none());
        assert!(!wait.needs_fast_capture());
    }

    #[test]
    fn capture_gap_matches_the_shell_sleep() {
        let unset = WaitTilFoundConfig {
            repeat_mode: RepeatMode::WaitUntilFound,
            wait_til_found_seconds: 2.0,
            ..Default::default()
        };
        assert_eq!(
            unset.capture_gap_ms(ANDROID_POLL_INTERVAL_MS),
            Some(ANDROID_POLL_INTERVAL_MS)
        );
        assert!(!unset.needs_fast_capture());

        let fast_interval = WaitTilFoundConfig {
            repeat_mode: RepeatMode::RepeatUntilFound,
            wait_til_found_interval_ms: 200,
            ..Default::default()
        };
        assert_eq!(
            fast_interval.capture_gap_ms(ANDROID_POLL_INTERVAL_MS),
            Some(200)
        );
        assert!(fast_interval.needs_fast_capture());

        let capped = WaitTilFoundConfig {
            repeat_mode: RepeatMode::WaitWhileFound,
            wait_til_found_seconds: 0.2,
            ..Default::default()
        };
        assert_eq!(capped.capture_gap_ms(ANDROID_POLL_INTERVAL_MS), Some(200));
        assert!(capped.needs_fast_capture());

        let slow_timeout = WaitTilFoundConfig {
            repeat_mode: RepeatMode::WaitUntilFound,
            wait_til_found_seconds: 0.4,
            ..Default::default()
        };
        assert_eq!(
            slow_timeout.capture_gap_ms(ANDROID_POLL_INTERVAL_MS),
            Some(400)
        );
        assert!(!slow_timeout.needs_fast_capture());

        let at_floor = WaitTilFoundConfig {
            repeat_mode: RepeatMode::RepeatWhileFound,
            wait_til_found_interval_ms: SCREENSHOT_MIN_GAP_MS,
            ..Default::default()
        };
        assert!(!at_floor.needs_fast_capture());

        let slow_repeat = WaitTilFoundConfig {
            repeat_mode: RepeatMode::RepeatUntilFound,
            ..Default::default()
        };
        assert_eq!(
            slow_repeat.capture_gap_ms(ANDROID_POLL_INTERVAL_MS),
            Some(ANDROID_POLL_INTERVAL_MS)
        );
        assert!(!slow_repeat.needs_fast_capture());
    }

    #[test]
    fn match_field_clamps() {
        assert_eq!(clamp_match_blur(-3), MIN_MATCH_BLUR);
        assert_eq!(clamp_match_blur(500), MAX_MATCH_BLUR);
        assert_eq!(clamp_match_scale_percent(0), MIN_MATCH_SCALE_PERCENT);
        assert_eq!(clamp_match_scale_percent(200), MAX_MATCH_SCALE_PERCENT);
        assert_eq!(
            clamp_match_scale_percent(DEFAULT_MATCH_SCALE_PERCENT),
            DEFAULT_MATCH_SCALE_PERCENT
        );
        assert_eq!(clamp_match_tolerance(2.0), MAX_NORMED_MATCH_TOLERANCE);
        assert_eq!(clamp_color_tolerance(150), MAX_COLOR_TOLERANCE);
        assert_eq!(clamp_ocr_threshold(300), MAX_OCR_THRESHOLD);
        assert_eq!(clamp_ocr_resize(0.001), MIN_OCR_RESIZE);
    }
}

/// One node in a macro action tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Action {
    /// Runtime identity. Written as `uid` only when present on decode; never
    /// serialized by default (see `action_to_map_with_uid` inject path).
    #[serde(default, rename = "uid", skip_serializing)]
    pub id: ActionId,
    /// Skip this action, and anything it would run, when the macro runs.
    #[serde(default, skip_serializing_if = "is_false")]
    pub disabled: bool,
    /// `Some(true)` shows the Else folder. `Some(false)` hides it without
    /// dropping else children. `None` shows the folder only when it already
    /// has children (saved macros from before the toggle).
    #[serde(
        default,
        rename = "elseenabled",
        skip_serializing_if = "Option::is_none"
    )]
    pub else_enabled: Option<bool>,
    #[serde(flatten)]
    pub kind: ActionKind,
}

impl Action {
    /// New action with a fresh runtime id.
    pub fn new(kind: ActionKind) -> Self {
        Self {
            id: ActionId::new(),
            disabled: false,
            else_enabled: None,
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

    pub fn is_detection(&self) -> bool {
        self.kind.is_detection()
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

    /// Reassign fresh [`ActionId`]s to this action and all children / Else children.
    pub fn reassign_uids(&mut self) {
        self.id = ActionId::new();
        self.for_each_child_mut(|kid| kid.reassign_uids());
    }

    /// True when this kind can own an Else folder (Conditional or detection).
    pub fn has_else_folder(&self) -> bool {
        self.kind.has_else_folder()
    }

    /// Else folder is painted and its children may run.
    ///
    /// Off until the user adds it, except a saved action that already has else
    /// children and never stored [`Self::else_enabled`].
    pub fn else_folder_visible(&self) -> bool {
        if !self.has_else_folder() {
            return false;
        }
        match self.else_enabled {
            Some(on) => on,
            None => self.else_children().is_some_and(|kids| !kids.is_empty()),
        }
    }

    /// Show the Else folder. No-op when this kind has no else list or it is already shown.
    pub fn enable_else_folder(&mut self) -> bool {
        if !self.has_else_folder() || self.else_folder_visible() {
            return false;
        }
        self.else_enabled = Some(true);
        true
    }

    /// Hide the Else folder. Children in the else list stay put.
    pub fn disable_else_folder(&mut self) -> bool {
        if !self.else_folder_visible() {
            return false;
        }
        self.else_enabled = Some(false);
        true
    }

    pub fn display_name(&self) -> String {
        self.kind.display_name()
    }

    /// If this is a key/click [`PressState::Down`], a matching `Up` action (fresh id).
    ///
    /// Used when inserting a hold so the release is paired immediately below.
    pub fn matching_release(&self) -> Option<Action> {
        match &self.kind {
            ActionKind::Click { button, state } if state.is_down() => {
                Some(Action::new(ActionKind::Click {
                    button: *button,
                    state: PressState::Up,
                }))
            }
            ActionKind::Key { key, state } if state.is_down() => {
                Some(Action::new(ActionKind::Key {
                    key: key.clone(),
                    state: PressState::Up,
                }))
            }
            _ => None,
        }
    }

    /// True when `other` is the opposite press of the same key or mouse button
    /// ([`PressState::Down`] ↔ [`PressState::Up`]; Tap does not pair).
    pub fn is_press_pair_of(&self, other: &Action) -> bool {
        match (&self.kind, &other.kind) {
            (
                ActionKind::Key {
                    key: key_a,
                    state: state_a,
                },
                ActionKind::Key {
                    key: key_b,
                    state: state_b,
                },
            ) => key_a.eq_ignore_ascii_case(key_b) && press_states_pair(*state_a, *state_b),
            (
                ActionKind::Click {
                    button: button_a,
                    state: state_a,
                },
                ActionKind::Click {
                    button: button_b,
                    state: state_b,
                },
            ) => button_a == button_b && press_states_pair(*state_a, *state_b),
            _ => false,
        }
    }
}

/// Creates the empty macro root loop (`name: root`, nil UID, count 1).
pub fn root_loop(subactions: Vec<Action>) -> Action {
    Action {
        id: ActionId::root(),
        disabled: false,
        else_enabled: None,
        kind: ActionKind::Loop {
            name: "root".into(),
            count: ScalarValue::Int(1),
            subactions,
        },
    }
}

fn press_states_pair(a: PressState, b: PressState) -> bool {
    matches!(
        (a, b),
        (PressState::Down, PressState::Up) | (PressState::Up, PressState::Down)
    )
}
