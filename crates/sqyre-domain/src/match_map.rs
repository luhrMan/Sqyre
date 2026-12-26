//! Template-match score grid shared by the matcher and match previews.

/// Correlation result map: size `(W−w+1)×(H−h+1)`, row-major `f32`.
#[derive(Clone, Debug, PartialEq)]
pub struct MatchMap {
    pub width: usize,
    pub height: usize,
    pub scores: Vec<f32>,
}
