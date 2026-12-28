//! An overlay button: an always-on-top screen button that starts the macro
//! it is named after, stored in its program's entities.

use crate::{kind, CoordRef, MatchMethod, Millis, Percent, Rgb, Unused};
use serde::{Deserialize, Serialize};

crate::wire_default!(
    /// A button's glyph size, in points.
    pub(crate) ButtonSize: f64 = 26.0
);
crate::wire_default!(
    /// A button's corner rounding, in points.
    pub(crate) CornerRadius: f64 = 8.0
);
crate::wire_default!(
    /// A button's border width, in points.
    pub(crate) BorderWidth: f64 = 1.5
);
crate::wire_default!(
    /// A colour drawn fully opaque.
    pub(crate) Opaque: u8 = 255
);
crate::wire_default!(
    /// How alike a match must be for a button to show.
    pub(crate) GateTolerance: f64 = 0.95
);
crate::wire_default!(
    /// How often a button looks for its items.
    pub(crate) GateInterval: Millis<i32> = Millis(250)
);

/// A screen button that starts the macro it is named after, shown while its
/// program is in front.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, crate::Fields)]
pub struct OverlayButton {
    /// The button is drawn.
    #[serde(default = "crate::On::value", skip_serializing_if = "crate::On::is")]
    pub enabled: bool,
    /// The icon's name (`play`, `lightning`); empty for the play icon.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
    /// A point the button sits on, followed each frame; x and y are used
    /// when it is unset or cannot be found.
    #[serde(default, skip_serializing_if = "CoordRef::is_unset")]
    #[field(section = "Position")]
    pub point: CoordRef<kind::Point>,
    /// The button's left edge on the desktop, in points.
    #[serde(default, skip_serializing_if = "crate::is_default")]
    pub x: f64,
    /// The button's top edge on the desktop, in points.
    #[serde(default, skip_serializing_if = "crate::is_default")]
    #[field(beside)]
    pub y: f64,
    /// The glyph's size, in points.
    #[serde(default = "ButtonSize::value", skip_serializing_if = "ButtonSize::is")]
    #[field(kind = Bounded(Bounded::BUTTON_SIZE), section = "Shape")]
    pub size: f64,
    /// The corners' rounding, in points; 0 for square.
    #[serde(
        rename = "cornerradius",
        default = "CornerRadius::value",
        skip_serializing_if = "CornerRadius::is"
    )]
    #[field(advanced, kind = Bounded(Bounded::CORNER_RADIUS))]
    pub corner_radius: f64,
    /// The border's width, in points; 0 for none.
    #[serde(
        rename = "borderwidth",
        default = "BorderWidth::value",
        skip_serializing_if = "BorderWidth::is"
    )]
    #[field(advanced, kind = Bounded(Bounded::BORDER_WIDTH), section = "Border")]
    pub border_width: f64,
    /// The border's colour; unset for Sqyre gold.
    #[serde(
        rename = "bordercolor",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    #[field(advanced)]
    pub border_color: Option<Rgb>,
    /// The border's opacity, 0 to 255.
    #[serde(
        rename = "borderalpha",
        default = "Opaque::value",
        skip_serializing_if = "Opaque::is"
    )]
    #[field(advanced, kind = Bounded(Bounded::OPACITY))]
    pub border_alpha: u8,
    /// The background's colour; unset for black.
    #[serde(rename = "bgcolor", default, skip_serializing_if = "Option::is_none")]
    #[field(advanced, label = "Background color", section = "Background")]
    pub bg_color: Option<Rgb>,
    /// The background's opacity, 0 to 255; 0 for no background.
    #[serde(rename = "bgalpha", default, skip_serializing_if = "crate::is_default")]
    #[field(advanced, label = "Background alpha", kind = Bounded(Bounded::OPACITY))]
    pub bg_alpha: u8,
    /// The icon's colour; unset for cream.
    #[serde(rename = "iconcolor", default, skip_serializing_if = "Option::is_none")]
    #[field(advanced, section = "Icon tint")]
    pub icon_color: Option<Rgb>,
    /// The icon's opacity, 0 to 255.
    #[serde(
        rename = "iconalpha",
        default = "Opaque::value",
        skip_serializing_if = "Opaque::is"
    )]
    #[field(advanced, kind = Bounded(Bounded::OPACITY))]
    pub icon_alpha: u8,
    /// The icon's colour under the pointer; unset for Sqyre gold.
    #[serde(
        rename = "iconhovercolor",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    #[field(advanced, label = "Icon hover color")]
    pub icon_hover_color: Option<Rgb>,
    /// Show the button only while one of these items is on screen.
    #[serde(flatten, default, with = "show_when_found")]
    #[field(label = "Show when found", section = "Visibility")]
    pub show_when_found: Option<ShowWhenFound>,
}

impl Default for OverlayButton {
    fn default() -> Self {
        Self {
            enabled: true,
            icon: String::new(),
            point: CoordRef::default(),
            x: 0.0,
            y: 0.0,
            size: ButtonSize::value(),
            corner_radius: CornerRadius::value(),
            border_width: BorderWidth::value(),
            border_color: None,
            border_alpha: Opaque::value(),
            bg_color: None,
            bg_alpha: 0,
            icon_color: None,
            icon_alpha: Opaque::value(),
            icon_hover_color: None,
            show_when_found: None,
        }
    }
}

impl Unused for OverlayButton {}

/// The items an overlay button waits for, and how it looks for them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, crate::Fields)]
pub struct ShowWhenFound {
    /// The items whose match shows the button.
    #[serde(rename = "showwhenfound")]
    #[field(label = "Items")]
    pub targets: Vec<crate::ItemRef>,
    /// Where on screen to look; unset for the whole screen.
    #[serde(
        rename = "searcharea",
        default,
        skip_serializing_if = "CoordRef::is_unset"
    )]
    pub search_area: CoordRef<kind::SearchArea>,
    /// How alike a match must be, 0 to 1.
    #[serde(
        default = "GateTolerance::value",
        skip_serializing_if = "GateTolerance::is"
    )]
    #[field(kind = Bounded(Bounded::MATCH_TOLERANCE))]
    pub tolerance: f64,
    /// How much the screen and the items are blurred before matching.
    #[serde(
        default = "crate::ImageBlur::value",
        skip_serializing_if = "crate::ImageBlur::is"
    )]
    #[field(advanced, kind = Bounded(Bounded::BLUR))]
    pub blur: i32,
    /// How much of the search crop's resolution is used for matching.
    #[serde(
        rename = "matchscalepercent",
        default = "crate::MatchScalePercent::value",
        skip_serializing_if = "crate::MatchScalePercent::is"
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
    /// The time between looks.
    #[serde(
        default = "GateInterval::value",
        skip_serializing_if = "GateInterval::is"
    )]
    #[field(advanced, kind = Bounded(Bounded::GATE_INTERVAL))]
    pub interval: Millis<i32>,
}

impl Default for ShowWhenFound {
    fn default() -> Self {
        Self {
            targets: Vec::new(),
            search_area: CoordRef::default(),
            tolerance: GateTolerance::value(),
            blur: crate::ImageBlur::value(),
            match_scale_percent: crate::MatchScalePercent::value(),
            match_method: MatchMethod::default(),
            interval: GateInterval::value(),
        }
    }
}

impl Unused for ShowWhenFound {}

/// [`ShowWhenFound`] written beside the button's other keys: on when any
/// of its keys is written, and then `showwhenfound` must be.
mod show_when_found {
    use super::{GateInterval, GateTolerance, ShowWhenFound};
    use crate::{kind, CoordRef, MatchMethod, Millis, Percent};
    use serde::de::Error as _;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Deserialize)]
    struct Written {
        #[serde(rename = "showwhenfound")]
        targets: Option<Vec<crate::ItemRef>>,
        #[serde(rename = "searcharea")]
        search_area: Option<CoordRef<kind::SearchArea>>,
        tolerance: Option<f64>,
        blur: Option<i32>,
        #[serde(rename = "matchscalepercent")]
        match_scale_percent: Option<Percent<i32>>,
        #[serde(rename = "matchmethod")]
        match_method: Option<MatchMethod>,
        interval: Option<Millis<i32>>,
    }

    pub fn serialize<S: Serializer>(g: &Option<ShowWhenFound>, s: S) -> Result<S::Ok, S::Error> {
        g.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<ShowWhenFound>, D::Error> {
        let w = Written::deserialize(d)?;
        let others = w.search_area.is_some()
            || w.tolerance.is_some()
            || w.blur.is_some()
            || w.match_scale_percent.is_some()
            || w.match_method.is_some()
            || w.interval.is_some();
        let Some(targets) = w.targets else {
            return match others {
                false => Ok(None),
                true => Err(D::Error::missing_field("showwhenfound")),
            };
        };
        Ok(Some(ShowWhenFound {
            targets,
            search_area: w.search_area.unwrap_or_default(),
            tolerance: w.tolerance.unwrap_or_else(GateTolerance::value),
            blur: w.blur.unwrap_or_else(crate::ImageBlur::value),
            match_scale_percent: w
                .match_scale_percent
                .unwrap_or_else(crate::MatchScalePercent::value),
            match_method: w.match_method.unwrap_or_default(),
            interval: w.interval.unwrap_or_else(GateInterval::value),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(yaml: &str) -> Result<OverlayButton, String> {
        serde_yaml::from_str(yaml).map_err(|e| e.to_string())
    }

    #[test]
    fn show_when_found_is_on_when_its_items_are_written() {
        assert_eq!(read("icon: play\n").unwrap().show_when_found, None);
        assert_eq!(
            read("showwhenfound: []\n").unwrap().show_when_found,
            Some(ShowWhenFound::default())
        );
        let gate = read("showwhenfound: [Game~Bag]\nblur: 2\n")
            .unwrap()
            .show_when_found
            .unwrap();
        assert_eq!(
            (gate.targets.as_slice(), gate.blur),
            (&[crate::ItemRef::item("Game", "Bag")][..], 2)
        );
        assert!(read("blur: 2\n").unwrap_err().contains("showwhenfound"));
        assert!(read("showwhenfound: [a]\nblur: lots\n").is_err());
    }
}
