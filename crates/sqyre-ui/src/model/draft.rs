//! An edited value beside the value it was opened with.

/// A value under edit and its baseline (the value when editing began). Save
/// enables while they differ.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Draft<T> {
    /// The edited value; forms write here.
    pub(crate) value: T,
    baseline: T,
}

impl<T: Clone + PartialEq> Draft<T> {
    /// Start editing `value`: it is also the baseline.
    pub(crate) fn new(value: T) -> Self {
        Self {
            baseline: value.clone(),
            value,
        }
    }

    /// The edit differs from where it began.
    pub(crate) fn is_dirty(&self) -> bool {
        self.value != self.baseline
    }
}

#[cfg(test)]
mod tests {
    use super::Draft;

    #[test]
    fn dirty_only_while_value_differs_from_baseline() {
        let mut d = Draft::new(3);
        assert!(!d.is_dirty());
        d.value = 4;
        assert!(d.is_dirty());
        d.value = 3;
        assert!(!d.is_dirty(), "editing back to the baseline is clean");
    }
}
