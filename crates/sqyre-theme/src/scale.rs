//! Ordered scales: space, size, line and radius. Values are built only
//! here; a caller picks a step, never a raw number.

/// Spacing density: one gap for every positive space step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Density {
    /// 2 pt gaps.
    Compact,
    /// 4 pt gaps.
    #[default]
    Normal,
    /// 6 pt gaps.
    Spacious,
}

impl Density {
    /// The density's one gap, in points.
    pub const fn points(self) -> f32 {
        match self {
            Self::Compact => 2.0,
            Self::Normal => 4.0,
            Self::Spacious => 6.0,
        }
    }
}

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
    /// The step's length at `density`: zero stays zero, and every
    /// other step is the density's one gap.
    pub const fn points(self, density: Density) -> f32 {
        match self {
            Self::None => 0.0,
            Self::Xs | Self::Sm | Self::Md | Self::Lg | Self::Xl => density.points(),
        }
    }
}

/// A fixed side length: list/process icons and the minimum pane heights
/// (today's `layout/metrics.rs` values).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Size {
    /// Scrollbar width: a thin bar hard against the panel edge.
    ScrollBar,
    /// The mark inside an icon square: a checkbox's check, a group's
    /// open/closed arrow.
    IconMark,
    /// The icon in a button, three quarters of [`Size::Icon`].
    ButtonIcon,
    /// List / field / process icon side.
    Icon,
    /// A column of a form: a checkbox's pair takes three, most numbers'
    /// four.
    FieldColumn,
    /// The Sqyre shield in the toolbar's brand button.
    BrandIcon,
    /// The smallest item cell in a tooltip's icon grid.
    TipCell,
    /// The largest: a few items fill the tooltip's width.
    TipCellMax,
    /// An item cell in a list's icon grid.
    GridCell,
    /// Soft floor for scrollable list / body panes.
    ScrollMin,
    /// Soft floor for editor panes needing more than a short scroll strip.
    EditorMin,
    /// The narrowest a side panel is dragged; past it, it closes.
    SidePanelMin,
    /// The width the side panels leave the centre panel.
    CenterPanelMin,
}

impl Size {
    pub const fn points(self) -> f32 {
        match self {
            Self::ScrollBar => 8.0,
            Self::IconMark => 12.0,
            Self::ButtonIcon => 13.5,
            Self::Icon => 18.0,
            Self::FieldColumn => 21.0,
            Self::BrandIcon => 22.0,
            Self::TipCell => 40.0,
            Self::TipCellMax => 112.0,
            Self::GridCell => 64.0,
            Self::ScrollMin => 40.0,
            Self::EditorMin => 80.0,
            Self::SidePanelMin => 96.0,
            Self::CenterPanelMin => 320.0,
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
const _: () = assert!(Space::None.points(Density::Normal) == 0.0);
const _: () = assert!(Space::Sm.points(Density::Compact) == 2.0);
const _: () = assert!(Space::Sm.points(Density::Normal) == 4.0);
const _: () = assert!(Space::Sm.points(Density::Spacious) == 6.0);
const _: () = assert!(Space::Xl.points(Density::Normal) == Space::Xs.points(Density::Normal));
const _: () = assert!(Size::ScrollBar.points() < Size::IconMark.points());
const _: () = assert!(Size::IconMark.points() < Size::ButtonIcon.points());
const _: () = assert!(Size::ButtonIcon.points() < Size::Icon.points());
const _: () = assert!(Size::Icon.points() < Size::FieldColumn.points());
const _: () = assert!(Size::FieldColumn.points() < Size::BrandIcon.points());
const _: () = assert!(Size::BrandIcon.points() < Size::ScrollMin.points());
const _: () = assert!(Size::ScrollMin.points() < Size::EditorMin.points());
const _: () = assert!(Size::EditorMin.points() < Size::SidePanelMin.points());
const _: () = assert!(Size::SidePanelMin.points() < Size::CenterPanelMin.points());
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
        assert_eq!(Space::None.points(Density::Normal), 0.0);
        assert_eq!(
            Space::Xs.points(Density::Normal),
            Space::Xl.points(Density::Normal)
        );
        let radii = [Radius::Xs, Radius::Sm, Radius::Md, Radius::Lg];
        assert!(radii.windows(2).all(|w| w[0].points() < w[1].points()));
        assert!(Line::Hairline.width() < Line::Mark.width());
        assert!(Line::Mark.width() < Line::Focus.width());
        let sizes = [
            Size::ScrollBar,
            Size::IconMark,
            Size::ButtonIcon,
            Size::Icon,
            Size::FieldColumn,
            Size::BrandIcon,
            Size::ScrollMin,
            Size::EditorMin,
            Size::SidePanelMin,
            Size::CenterPanelMin,
        ];
        assert!(sizes.windows(2).all(|w| w[0].points() < w[1].points()));
    }

    /// Compact, normal, and spacious remap every positive space
    /// step to one gap; the zero step stays zero (`layout.md`).
    #[test]
    fn density_remaps_every_positive_space_step_to_one_gap() {
        let steps = [Space::Xs, Space::Sm, Space::Md, Space::Lg, Space::Xl];
        for (density, gap) in [
            (Density::Compact, 2.0),
            (Density::Normal, 4.0),
            (Density::Spacious, 6.0),
        ] {
            assert_eq!(Space::None.points(density), 0.0);
            for step in steps {
                assert_eq!(step.points(density), gap);
            }
        }
    }
}
