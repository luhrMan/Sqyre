//! Find Pixel: the pixels of one colour in the search area.

use super::{Cells, Find, Looked, Miss, Searcher};
use crate::error::Failure;
use crate::run::{Frame, Runner, Step};
use crate::ActionError;
use sqyre_domain::{Action, ColorSource, FindPixel, Percent, Rgb, VariableStore};
use sqyre_ports::{Capture, DesktopRect, PixelInput};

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
        cells: Option<&Cells>,
        _vars: &VariableStore,
    ) -> Result<Looked, Miss> {
        // A hole shows the colour furthest from the wanted one, or its pixels
        // would hide close matches in the cells beside it.
        let Rgb { r, g, b } = self.color;
        let furthest = [r, g, b].map(|c| if c < 128 { 255 } else { 0 });
        let shown = cells.map(|cells| cells.image(capture, furthest));
        let input = PixelInput {
            region: shown.as_ref().unwrap_or(&capture.image),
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
            .map(|(x, y)| (capture.rect.x + x, capture.rect.y + y))
            // At a wide tolerance even the furthest colour matches.
            .filter(|at| cells.is_none_or(|cells| cells.contains(*at)))
            .map(|(x, y)| Find::plain(DesktopRect::new(x, y, 1, 1), name.clone()))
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
