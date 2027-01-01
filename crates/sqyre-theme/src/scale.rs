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
    /// How high a colour scale's bar is.
    LegendHeight,
    /// The mark inside an icon square: a checkbox's check, a group's
    /// open/closed arrow.
    IconMark,
    /// The icon in a button, three quarters of [`Size::Icon`].
    ButtonIcon,
    /// List / field / process icon side.
    Icon,
    /// The Sqyre shield in the toolbar's brand button.
    BrandIcon,
    /// An item cell in a tooltip's icon grid.
    TipCell,
    /// An item cell in a list's icon grid, and the largest a preview of
    /// an icon gets.
    GridCell,
    /// Soft floor for scrollable list / body panes.
    ScrollMin,
    /// Soft floor for editor panes needing more than a short scroll strip.
    EditorMin,
    /// How wide a colour scale's bar is.
    LegendWidth,
    /// The width the panel that holds the lists starts at.
    ListPanel,
    /// The width the panel that holds the forms starts at: a field's name
    /// and its editor stand side by side in it.
    FormPanel,
}

impl Size {
    pub const fn points(self) -> f32 {
        match self {
            Self::ScrollBar => 4.0,
            Self::LegendHeight => 10.0,
            Self::IconMark => 12.0,
            Self::ButtonIcon => 13.5,
            Self::Icon => 18.0,
            Self::BrandIcon => 22.0,
            Self::TipCell => 30.0,
            Self::GridCell => 64.0,
            Self::ScrollMin => 40.0,
            Self::EditorMin => 80.0,
            Self::LegendWidth => 120.0,
            Self::ListPanel => 200.0,
            Self::FormPanel => 300.0,
        }
    }
}

/// The box a picture of the screen (a search area, a log, a tool) is
/// shown in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picture {
    /// In an action's tooltip: half of [`Self::Tip`] each way.
    TipSmall,
    /// In any other tooltip.
    Tip,
    /// In a form or a list, as wide as its column.
    Form,
    /// A log's picture opened to its zoom view, as wide as its column.
    Expanded,
}

impl Picture {
    /// The widest and highest a tooltip's picture gets.
    const TIP: [f32; 2] = [450.0, 337.5];

    /// The box where `room` is the width on offer.
    pub const fn size(self, room: f32) -> [f32; 2] {
        let [width, wanted] = match self {
            Self::TipSmall => [room.min(Self::TIP[0] / 2.0), f32::INFINITY],
            Self::Tip => [room.min(Self::TIP[0]), f32::INFINITY],
            Self::Form => [room, room * 0.75],
            Self::Expanded => [room, room * 1.5],
        };
        [width, self.height(wanted)]
    }

    /// The `wanted` height, kept within what this picture may have.
    pub const fn height(self, wanted: f32) -> f32 {
        let (least, most) = match self {
            Self::TipSmall => (0.0, Self::TIP[1] / 2.0),
            Self::Tip => (0.0, Self::TIP[1]),
            Self::Form => (Size::EditorMin.points(), 240.0),
            Self::Expanded => (240.0, 480.0),
        };
        wanted.clamp(least, most)
    }
}

/// What marks a place on a picture, the same at every zoom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marker {
    /// The radius of a point's ring.
    PointRing,
    /// The radius of a point's dot, where a ring would not fit.
    PointDot,
    /// From a point to the end of each arm of its cross.
    PointArm,
    /// The side of the square at an area's corner.
    Handle,
    /// How near a corner a press takes hold of it.
    HandleReach,
}

impl Marker {
    pub const fn points(self) -> f32 {
        match self {
            Self::PointRing => 6.0,
            Self::PointDot => 1.5,
            Self::Handle => 9.0,
            Self::PointArm | Self::HandleReach => 10.0,
        }
    }
}

/// The share of the window's width and height that every surface over the
/// page (a tooltip, popup, menu, prompt or window) leaves clear at each of
/// its edges.
pub const SURFACE_INSET: f32 = 0.05;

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
const _: () = assert!(Size::ScrollBar.points() < Size::LegendHeight.points());
const _: () = assert!(Size::LegendHeight.points() < Size::IconMark.points());
const _: () = assert!(Size::IconMark.points() < Size::ButtonIcon.points());
const _: () = assert!(Size::ButtonIcon.points() < Size::Icon.points());
const _: () = assert!(Size::Icon.points() < Size::BrandIcon.points());
const _: () = assert!(Size::BrandIcon.points() < Size::TipCell.points());
const _: () = assert!(Size::TipCell.points() < Size::ScrollMin.points());
const _: () = assert!(Size::ScrollMin.points() < Size::GridCell.points());
const _: () = assert!(Size::GridCell.points() < Size::EditorMin.points());
const _: () = assert!(Size::EditorMin.points() < Size::LegendWidth.points());
const _: () = assert!(Size::LegendWidth.points() < Size::ListPanel.points());
const _: () = assert!(Size::ListPanel.points() < Size::FormPanel.points());
const _: () = assert!(Marker::PointRing.points() < Marker::PointArm.points());
const _: () = assert!(Marker::Handle.points() / 2.0 < Marker::HandleReach.points());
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
    }

    /// A picture in a column follows its width within limits; a
    /// tooltip's stops at its own size, an action's at half that.
    #[test]
    fn pictures_keep_within_their_limits() {
        assert_eq!(Picture::Form.size(60.0), [60.0, 80.0]);
        assert_eq!(Picture::Form.size(200.0), [200.0, 150.0]);
        assert_eq!(Picture::Form.size(600.0), [600.0, 240.0]);
        assert_eq!(Picture::Expanded.size(100.0), [100.0, 240.0]);
        assert_eq!(Picture::Expanded.size(600.0), [600.0, 480.0]);
        let [width, height] = Picture::Tip.size(f32::INFINITY);
        assert_eq!(Picture::Tip.size(100.0), [100.0, height]);
        let half = [width / 2.0, height / 2.0];
        assert_eq!(Picture::TipSmall.size(f32::INFINITY), half);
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
