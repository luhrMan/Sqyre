//! Find Pixel: the pixels of one colour in the search area.

use super::{Find, Looked, Miss, Searcher};
use crate::error::Failure;
use crate::run::{Frame, Runner, Step};
use crate::ActionError;
use sqyre_next_domain::{Action, ColorSource, FindPixel, Percent, Rgb, VariableStore};
use sqyre_next_ports::{Capture, DesktopRect, PixelInput};

/// The colour a Find Pixel looks for, its variable read now.
pub(crate) fn colour(source: &ColorSource, vars: &VariableStore) -> Result<Rgb, Failure> {
    match source {
        ColorSource::Rgb(rgb) => Ok(*rgb),
        ColorSource::Var(name) => {
            let value = vars
                .get(name.key())
                .ok_or_else(|| ActionError::Unset { name: name.clone() })?;
            Ok(Rgb::parse(&value.as_display())
                .ok_or_else(|| ActionError::NotAColour { name: name.clone() })?)
        }
        ColorSource::Unset | ColorSource::Malformed(_) => Err(ActionError::NoColour.into()),
    }
}

struct Pixels {
    color: Rgb,
    tolerance: Percent<u32>,
}

impl Searcher for Pixels {
    fn search(
        &mut self,
        runner: &Runner<'_>,
        capture: &Capture,
        _vars: &VariableStore,
    ) -> Result<Looked, Miss> {
        let input = PixelInput {
            region: &capture.image,
            color: self.color,
            tolerance: self.tolerance,
            close_distance: runner.kit.options.close_match_distance,
        };
        let name = format!("#{}", self.color.to_wire());
        Ok(runner
            .kit
            .services
            .pixels
            .find(&input)
            .into_iter()
            .map(|(x, y)| {
                Find::plain(
                    DesktopRect::new(capture.rect.x + x, capture.rect.y + y, 1, 1),
                    name.clone(),
                )
            })
            .collect::<Vec<_>>()
            .into())
    }

    fn outputs(&self, _vars: &mut VariableStore, _looked: &Looked) {}
}

impl Runner<'_> {
    pub(crate) fn find_pixel(
        &mut self,
        action: &Action,
        find: &FindPixel,
        frame: &mut Frame<'_>,
    ) -> Step {
        let color = colour(&find.target_color, &frame.vars)?;
        let mut pixels = Pixels {
            color,
            tolerance: Percent(u32::try_from(find.color_tolerance.0).unwrap_or(0)),
        };
        self.detect(action, &find.detection, frame, &mut pixels)
    }
}
