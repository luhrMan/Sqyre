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
    /// List / chrome / process icon side.
    Icon,
    /// Soft floor for scrollable list / body panes.
    ScrollMin,
    /// Soft floor for editor panes needing more than a short scroll strip.
    EditorMin,
    /// Smallest a side panel may be dragged to.
    SidePanelMin,
    /// A side panel's default width (today's shell side-panel default).
    SidePanel,
}

impl Size {
    pub const fn points(self) -> f32 {
        match self {
            Self::Icon => 18.0,
            Self::ScrollMin => 40.0,
            Self::EditorMin => 80.0,
            Self::SidePanelMin => 120.0,
            Self::SidePanel => 200.0,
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
        assert!(Size::Icon.points() < Size::ScrollMin.points());
        assert!(Size::ScrollMin.points() < Size::EditorMin.points());
        assert!(Size::EditorMin.points() < Size::SidePanelMin.points());
        assert!(Size::SidePanelMin.points() < Size::SidePanel.points());
    }
}
