//! Ordered scales: space, size, line and radius. Values are built only
//! here; a caller picks a step, never a raw number.

/// A gap or inset, in points.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Space {
    None,
    Xs,
    Sm,
    Md,
    Lg,
    Xl,
}

impl Space {
    pub const fn points(self) -> f32 {
        match self {
            Self::None => 0.0,
            Self::Xs => 2.0,
            Self::Sm => 4.0,
            Self::Md => 8.0,
            Self::Lg => 12.0,
            Self::Xl => 16.0,
        }
    }
}

/// A fixed side length: list/process icons and the minimum pane heights
/// (today's `layout/metrics.rs` values).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Size {
    /// Scrollbar width: a thin bar hard against the panel edge.
    ScrollBar,
    /// List / chrome / process icon side.
    Icon,
    /// Soft floor for scrollable list / body panes.
    ScrollMin,
    /// Soft floor for editor panes needing more than a short scroll strip.
    EditorMin,
    /// The fixed label column every form row's editor aligns to.
    LabelColumn,
}

impl Size {
    pub const fn points(self) -> f32 {
        match self {
            Self::ScrollBar => 8.0,
            Self::Icon => 18.0,
            Self::ScrollMin => 40.0,
            Self::EditorMin => 80.0,
            Self::LabelColumn => 112.0,
        }
    }
}

/// A stroke width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Line {
    /// Frames, separators, hover strokes, window border.
    Hairline,
    /// Validation outlines, include/exclude tag outline, monitor outline.
    Mark,
    /// Keyboard focus ring, selection stroke, text cursor.
    Focus,
}

impl Line {
    pub const fn width(self) -> f32 {
        match self {
            Self::Hairline => 1.0,
            Self::Mark => 1.5,
            Self::Focus => 2.0,
        }
    }
}

/// A corner radius, smallest to largest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Radius {
    /// egui controls: buttons, checkboxes, text fields, numeric steppers.
    Xs,
    /// Section frames, icon-button hover chrome, keyboard focus ring.
    Sm,
    /// Pills, tag chips, action badges, windows, menus, popups.
    Md,
    /// Main window border and floating overlay buttons.
    Lg,
}

impl Radius {
    pub const fn points(self) -> f32 {
        match self {
            Self::Xs => 2.0,
            Self::Sm => 4.0,
            Self::Md => 6.0,
            Self::Lg => 8.0,
        }
    }
}

// Scale ordering, as compile-time asserts in today's tokens.rs style:
// a step revalued out of order fails here, not in a screenshot.
const _: () = assert!(Space::None.points() < Space::Xs.points());
const _: () = assert!(Space::Xs.points() < Space::Sm.points());
const _: () = assert!(Space::Sm.points() < Space::Md.points());
const _: () = assert!(Space::Md.points() < Space::Lg.points());
const _: () = assert!(Space::Lg.points() < Space::Xl.points());
const _: () = assert!(Size::ScrollBar.points() < Size::Icon.points());
const _: () = assert!(Size::Icon.points() < Size::ScrollMin.points());
const _: () = assert!(Size::ScrollMin.points() < Size::EditorMin.points());
const _: () = assert!(Size::EditorMin.points() < Size::LabelColumn.points());
const _: () = assert!(Line::Hairline.width() < Line::Mark.width());
const _: () = assert!(Line::Mark.width() < Line::Focus.width());
const _: () = assert!(Radius::Xs.points() < Radius::Sm.points());
const _: () = assert!(Radius::Sm.points() < Radius::Md.points());
const _: () = assert!(Radius::Md.points() < Radius::Lg.points());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scales_are_ordered() {
        let spaces = [
            Space::None,
            Space::Xs,
            Space::Sm,
            Space::Md,
            Space::Lg,
            Space::Xl,
        ];
        assert!(spaces.windows(2).all(|w| w[0].points() < w[1].points()));
        let radii = [Radius::Xs, Radius::Sm, Radius::Md, Radius::Lg];
        assert!(radii.windows(2).all(|w| w[0].points() < w[1].points()));
        assert!(Line::Hairline.width() < Line::Mark.width());
        assert!(Line::Mark.width() < Line::Focus.width());
        let sizes = [
            Size::ScrollBar,
            Size::Icon,
            Size::ScrollMin,
            Size::EditorMin,
            Size::LabelColumn,
        ];
        assert!(sizes.windows(2).all(|w| w[0].points() < w[1].points()));
    }
}
