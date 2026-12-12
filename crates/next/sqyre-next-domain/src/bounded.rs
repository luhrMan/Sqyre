//! Number fields with a fixed allowed range.

use std::ops::RangeInclusive;

/// A number field with a fixed allowed range: the range the editor clamps to,
/// the YAML schema advertises, and `sqyre-next-validate` reports. One constant per
/// field ([`Bounded::BLUR`], …) is the only place its range is written.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounded {
    /// Field name in messages ("blur", "delay (ms)").
    pub label: &'static str,
    pub min: f64,
    pub max: f64,
}

/// A number type a [`Bounded`] range applies to.
pub trait BoundedNum: Copy {
    fn from_f64(v: f64) -> Self;
}

impl BoundedNum for i32 {
    fn from_f64(v: f64) -> Self {
        v as i32
    }
}

impl BoundedNum for i64 {
    fn from_f64(v: f64) -> Self {
        v as i64
    }
}

impl BoundedNum for u64 {
    fn from_f64(v: f64) -> Self {
        v as u64
    }
}

impl BoundedNum for f32 {
    fn from_f64(v: f64) -> Self {
        v as f32
    }
}

impl BoundedNum for f64 {
    fn from_f64(v: f64) -> Self {
        v
    }
}

impl Bounded {
    pub const fn new(label: &'static str, min: f64, max: f64) -> Self {
        Self { label, min, max }
    }

    /// Gaussian blur amount for template match / OCR preprocess (`<= 0` skips blur).
    pub const BLUR: Self = Self::new("blur", 0.0, 99.0);
    /// Percent of the search crop used for Image Search / Match Check (`100` = full res).
    pub const MATCH_SCALE_PERCENT: Self = Self::new("match scale percent", 10.0, 100.0);
    pub const MATCH_TOLERANCE: Self = Self::new("tolerance", 0.0, 1.0);
    /// Per-channel color distance for Find Pixel (wire format 0–100).
    pub const COLOR_TOLERANCE: Self = Self::new("color tolerance", 0.0, 100.0);
    pub const OCR_THRESHOLD: Self = Self::new("min threshold", 0.0, 255.0);
    pub const OCR_RESIZE: Self = Self::new("resize", 0.01, 10.0);
    pub const TYPE_DELAY: Self = Self::new("delay (ms)", 0.0, 10_000.0);
    pub const SMOOTH_DELAY: Self = Self::new("smooth delay (ms)", 0.0, 10_000.0);
    pub const WAIT_INTERVAL: Self = Self::new("wait interval (ms)", 0.0, 3_600_000.0);
    /// How long a wait mode polls before giving up.
    pub const WAIT_SECONDS: Self = Self::new("wait seconds", 0.0, 1_000_000.0);
    /// While and detection-repeat iteration cap; `0` uses the run's own limit.
    pub const MAX_ITERATIONS: Self = Self::new("max iterations", 0.0, 10_000_000.0);
    /// Pause added to macro playback, in milliseconds.
    pub const MACRO_DELAY: Self = Self::new("macro delay (ms)", 0.0, 1_000.0);
    /// Smooth move speed curve ends (fractions of the path per step).
    pub const SMOOTH_LOW: Self = Self::new("smooth low", 0.0, 1.0);
    pub const SMOOTH_HIGH: Self = Self::new("smooth high", 0.0, 1.0);
    /// A colour's opacity, 0 (clear) to 255 (opaque).
    pub const OPACITY: Self = Self::new("opacity", 0.0, 255.0);
    /// How often an overlay button looks for its items, in milliseconds.
    pub const GATE_INTERVAL: Self = Self::new("interval (ms)", 100.0, 60_000.0);

    /// Every field range.
    pub const ALL: &'static [Self] = &[
        Self::BLUR,
        Self::MATCH_SCALE_PERCENT,
        Self::MATCH_TOLERANCE,
        Self::COLOR_TOLERANCE,
        Self::OCR_THRESHOLD,
        Self::OCR_RESIZE,
        Self::TYPE_DELAY,
        Self::SMOOTH_DELAY,
        Self::WAIT_INTERVAL,
        Self::WAIT_SECONDS,
        Self::MAX_ITERATIONS,
        Self::SMOOTH_LOW,
        Self::SMOOTH_HIGH,
        Self::MACRO_DELAY,
        Self::OPACITY,
        Self::GATE_INTERVAL,
    ];

    /// Whether `v` lies in the range (NaN does not).
    pub fn contains(self, v: f64) -> bool {
        (self.min..=self.max).contains(&v)
    }

    /// `v` limited to the range.
    pub fn clamp<T: BoundedNum + PartialOrd>(self, v: T) -> T {
        let (lo, hi) = (T::from_f64(self.min), T::from_f64(self.max));
        if v < lo {
            lo
        } else if v > hi {
            hi
        } else {
            v
        }
    }

    /// The range as `T` (for editor drag values).
    pub fn range<T: BoundedNum>(self) -> RangeInclusive<T> {
        T::from_f64(self.min)..=T::from_f64(self.max)
    }
}

#[cfg(test)]
mod tests {
    use super::Bounded;

    #[test]
    fn clamp_limits_ints_and_floats_to_the_range() {
        assert_eq!(Bounded::BLUR.clamp(-3), 0);
        assert_eq!(Bounded::BLUR.clamp(500), 99);
        assert_eq!(Bounded::MATCH_SCALE_PERCENT.clamp(0), 10);
        assert_eq!(Bounded::MATCH_SCALE_PERCENT.clamp(100), 100);
        assert_eq!(Bounded::MATCH_TOLERANCE.clamp(2.0), 1.0);
        assert_eq!(Bounded::COLOR_TOLERANCE.clamp(150), 100);
        assert_eq!(Bounded::OCR_THRESHOLD.clamp(300), 255);
        assert_eq!(Bounded::OCR_RESIZE.clamp(0.001), 0.01);
        assert_eq!(Bounded::TYPE_DELAY.clamp(42), 42);
    }

    #[test]
    fn range_and_contains_match_the_bounds() {
        assert_eq!(Bounded::BLUR.range::<i32>(), 0..=99);
        assert!(Bounded::OCR_RESIZE.contains(10.0));
        assert!(!Bounded::OCR_RESIZE.contains(10.001));
        assert!(!Bounded::OCR_RESIZE.contains(f64::NAN));
    }
}
