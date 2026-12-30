//! Drawn widgets' shared vocabulary: the [`Pen`] every painted
//! shape goes through (S38: styling lives in one place), and the
//! size units painted sizes are made of — [`Points`], sealed so a
//! length can only come from a theme step, a measurement, or
//! arithmetic on those, and [`Measured`], a size a painter measured
//! this frame. Raw `f32` lengths appear only at the egui boundary
//! (`Points::get`, allocation sizes built from them).

use sqyre_theme::{Line, Marker, Radius, Size, Space};

/// A length in egui points, sealed: its field is private and the
/// only constructors are the theme steps below, [`Points::measured`]
/// (a length a painter measured, e.g. laid-out text), and arithmetic
/// on `Points`. A zoom, a rate or a stroke-relative fraction is not
/// a `Points` and cannot be used as one (layout.md).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Points(f32);

impl Points {
    /// No length: the radius of square corners.
    pub(crate) const ZERO: Self = Self(0.0);

    /// A length measured from laid-out content this frame.
    pub(crate) const fn measured(points: f32) -> Self {
        Self(points)
    }

    /// The length at the egui boundary.
    pub(crate) const fn get(self) -> f32 {
        self.0
    }
}

impl From<Size> for Points {
    fn from(step: Size) -> Self {
        Self::measured(step.points())
    }
}

impl Points {
    /// A space step at `density`.
    pub(crate) fn space(step: Space, density: sqyre_theme::Density) -> Self {
        Self::measured(step.points(density))
    }
}

impl From<Radius> for Points {
    fn from(step: Radius) -> Self {
        Self::measured(step.points())
    }
}

impl From<Line> for Points {
    fn from(step: Line) -> Self {
        Self::measured(step.width())
    }
}

impl From<Marker> for Points {
    fn from(step: Marker) -> Self {
        Self::measured(step.points())
    }
}

impl std::ops::Add for Points {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self(self.0 + rhs.0)
    }
}

impl std::ops::Sub for Points {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self(self.0 - rhs.0)
    }
}

impl std::ops::Mul<f32> for Points {
    type Output = Self;

    fn mul(self, rhs: f32) -> Self {
        Self(self.0 * rhs)
    }
}

/// A size measured from laid-out content (a text galley today).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Measured {
    width: Points,
    height: Points,
}

impl Measured {
    /// Measure `text` one line at `font` (today's pill measuring:
    /// layout without wrapping, then read its size).
    pub(crate) fn text(
        ui: &egui::Ui,
        text: &str,
        font: egui::FontId,
        color: egui::Color32,
    ) -> Self {
        let size = ui
            .painter()
            .layout_no_wrap(text.to_owned(), font, color)
            .size();
        Self {
            width: Points::measured(size.x),
            height: Points::measured(size.y),
        }
    }

    /// A measured size from an already-laid-out galley's size.
    pub(crate) fn from_size(size: egui::Vec2) -> Self {
        Self {
            width: Points::measured(size.x),
            height: Points::measured(size.y),
        }
    }

    pub(crate) const fn width(self) -> Points {
        self.width
    }

    pub(crate) const fn height(self) -> Points {
        self.height
    }
}

/// A painter thin enough that painted widgets name shapes only
/// through here, never raw egui shape calls at their call sites.
pub(crate) struct Pen<'a>(&'a egui::Painter);

impl<'a> Pen<'a> {
    pub(crate) fn new(painter: &'a egui::Painter) -> Self {
        Self(painter)
    }

    pub(crate) fn ctx(&self) -> &egui::Context {
        self.0.ctx()
    }

    /// A rounded rect filled with a repeating texture (the
    /// transparency checkerboard).
    pub(crate) fn rect_textured(
        &self,
        rect: egui::Rect,
        radius: Points,
        fill: egui::Color32,
        tex: egui::TextureId,
        uv: egui::Rect,
    ) {
        self.0
            .add(egui::epaint::RectShape::filled(rect, radius.get(), fill).with_texture(tex, uv));
    }

    /// A stroke `width` (a `Line` step at the call site) in `color`.
    pub(crate) fn stroke(&self, width: Points, color: egui::Color32) -> egui::Stroke {
        egui::Stroke::new(width.get(), color)
    }

    pub(crate) fn line(&self, points: Vec<egui::Pos2>, stroke: egui::Stroke) {
        self.0.add(egui::Shape::line(points, stroke));
    }

    pub(crate) fn segment(&self, points: [egui::Pos2; 2], stroke: egui::Stroke) {
        self.0.line_segment(points, stroke);
    }

    pub(crate) fn circle_stroke(&self, center: egui::Pos2, radius: Points, stroke: egui::Stroke) {
        self.0.circle_stroke(center, radius.get(), stroke);
    }

    pub(crate) fn circle_filled(&self, center: egui::Pos2, radius: Points, color: egui::Color32) {
        self.0.circle_filled(center, radius.get(), color);
    }

    pub(crate) fn rect_stroke(
        &self,
        rect: egui::Rect,
        radius: Points,
        stroke: egui::Stroke,
        kind: egui::StrokeKind,
    ) {
        self.0.rect_stroke(rect, radius.get(), stroke, kind);
    }

    pub(crate) fn rect_filled(&self, rect: egui::Rect, radius: Points, fill: egui::Color32) {
        self.0.rect_filled(rect, radius.get(), fill);
    }

    pub(crate) fn polygon_filled(&self, points: Vec<egui::Pos2>, fill: egui::Color32) {
        self.0.add(egui::Shape::convex_polygon(
            points,
            fill,
            egui::Stroke::NONE,
        ));
    }

    pub(crate) fn closed_line(&self, points: Vec<egui::Pos2>, stroke: egui::Stroke) {
        self.0.add(egui::Shape::closed_line(points, stroke));
    }

    /// Hold a place under what is painted next, for
    /// [`Self::fill_behind`].
    pub(crate) fn hold_place(&self) -> egui::layers::ShapeIdx {
        self.0.add(egui::Shape::Noop)
    }

    /// Fill `rects` in the place `held`, under what was painted since.
    pub(crate) fn fill_behind(
        &self,
        held: egui::layers::ShapeIdx,
        rects: Vec<(egui::Rect, egui::Color32)>,
        radius: Points,
    ) {
        let filled = |(rect, fill)| egui::Shape::rect_filled(rect, radius.get(), fill);
        self.0.set(
            held,
            egui::Shape::Vec(rects.into_iter().map(filled).collect()),
        );
    }

    /// Lay out one line of text for [`Self::galley`].
    pub(crate) fn layout_no_wrap(
        &self,
        text: String,
        font: egui::FontId,
        color: egui::Color32,
    ) -> std::sync::Arc<egui::Galley> {
        self.0.layout_no_wrap(text, font, color)
    }

    /// Paint texture `tex` stretched over `rect` (whole-image `uv`).
    pub(crate) fn image(
        &self,
        tex: egui::TextureId,
        rect: egui::Rect,
        uv: egui::Rect,
        tint: egui::Color32,
    ) {
        self.0.image(tex, rect, uv, tint);
    }

    /// Paint a laid-out galley at `pos`.
    pub(crate) fn galley(
        &self,
        pos: egui::Pos2,
        galley: std::sync::Arc<egui::Galley>,
        color: egui::Color32,
    ) {
        self.0.galley(pos, galley, color);
    }

    /// A rounded rect filled and stroked in one shape (button faces,
    /// type badges).
    pub(crate) fn rect(
        &self,
        rect: egui::Rect,
        radius: Points,
        fill: egui::Color32,
        stroke: egui::Stroke,
        kind: egui::StrokeKind,
    ) {
        self.0.rect(rect, radius.get(), fill, stroke, kind);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_convert_theme_steps_and_arithmetic() {
        assert_eq!(Points::from(Size::Icon).get(), 18.0);
        assert_eq!(Points::from(Size::ScrollMin).get(), 40.0);
        let density = sqyre_theme::Density::Normal;
        assert_eq!(Points::space(Space::None, density).get(), 0.0);
        assert_eq!(Points::space(Space::Sm, density).get(), 4.0);
        assert_eq!(Points::from(Radius::Md).get(), 6.0);
        assert_eq!(
            (Points::space(Space::Sm, density) + Points::space(Space::Lg, density)).get(),
            8.0
        );
        assert_eq!(
            (Points::from(Size::Icon) - Points::space(Space::Xs, density)).get(),
            14.0
        );
        assert_eq!((Points::from(Size::Icon) * 0.5).get(), 9.0);
    }

    #[test]
    fn measured_text_has_positive_size() {
        let ctx = egui::Context::default();
        let mut captured = None;
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let font = egui::TextStyle::Small.resolve(ui.style());
            captured = Some(Measured::text(ui, "Ag", font, egui::Color32::WHITE));
        })
        .drop_without_applying_deltas();
        let measured = captured.expect("measured text");
        assert!(measured.width().get() > 0.0, "width {measured:?}");
        assert!(measured.height().get() > 0.0, "height {measured:?}");
        // Wider text measures wider.
        let ctx = egui::Context::default();
        let mut wide = None;
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let font = egui::TextStyle::Small.resolve(ui.style());
            wide = Some(Measured::text(ui, "AgAgAg", font, egui::Color32::WHITE));
        })
        .drop_without_applying_deltas();
        assert!(
            wide.expect("wide text").width().get() > measured.width().get(),
            "more text must measure wider"
        );
    }
}
