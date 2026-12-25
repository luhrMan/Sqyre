//! Picks made on the desktop for a field: a point, an area, a colour or a
//! search area's cells (`recording-input.md`).

#[cfg(test)]
mod tests;

use sqyre_bridges::{ClickTarget, Picked};
use sqyre_domain::{kind, AreaTarget, CoordRef, EntityId};
use sqyre_ui::{Path, Segment};
#[cfg(any(target_os = "linux", target_os = "windows"))]
use {crate::placement::centre, sqyre_ports::DesktopRect};

use crate::field_path::{area_field_at, coord_target_at, set_coord_field};
use crate::forms::ACTION_FORM;
use crate::placement::{placed_grid, PlaceCtx, PlacedGrid};
use crate::view::overlays::run_prompt_path;
use crate::SqyreApp;

/// A screen pick armed from a form field or a run's Prompt
/// (`recording-input.md`): the field's walk segments below the action
/// form or the Prompt, and its full walk path (for error reports on
/// the asking form).
#[derive(Clone)]
pub(crate) struct ScreenPick {
    /// The action whose form asked; none for Screen Cap or a Prompt.
    pub(crate) action: Option<EntityId<kind::Action>>,
    pub(crate) segments: Vec<Segment>,
    pub(crate) path: Path,
}

impl SqyreApp {
    /// Arm a screen pick for the field at `path`: a coord or color
    /// field (the last segment is its button's `pick-screen`), or a
    /// search area's cells (`pick-cells`), in the action form or a
    /// run's Prompt (`recording-input.md`): the grab takes the desktop
    /// until the pick finishes.
    /// Macro hotkeys suspend while it is armed.
    pub(crate) fn open_screen_pick(&mut self, path: &Path) {
        let segments = path.segments();
        let Some((button, field_path)) = segments.split_last() else {
            return;
        };
        let cells = *button == Segment::Field("pick-cells");
        let form = field_path.strip_prefix(ACTION_FORM);
        let action = form.and_then(|rest| Some((self.form_action()?, rest)));
        let (id, rest, target) = if let Some((action, rest)) = action {
            let Some(target) = coord_target_at(&action.kind, rest) else {
                return;
            };
            (Some(action.id), rest, target)
        } else if let Some(rest) = field_path.strip_prefix(run_prompt_path().segments()) {
            (None, rest, ClickTarget::Cells)
        } else {
            return;
        };
        let target = if cells { ClickTarget::Cells } else { target };
        self.core.platform.bridges.chords.suspend();
        self.core.platform.bridges.screen_click.arm(target);
        self.screen_pick = Some(ScreenPick {
            action: id,
            segments: rest.to_vec(),
            path: path.clone(),
        });
    }

    /// The search area whose cells are being picked, as its field has
    /// it now, and its grid on the desktop.
    fn picked_cells(&self) -> Option<(AreaTarget, PlacedGrid)> {
        let pick = self.screen_pick.as_ref()?;
        let area = match (pick.action, pick.segments.as_slice()) {
            (Some(id), segments) => {
                let action = self.form_action().filter(|action| action.id == id)?;
                area_field_at(&action.kind, segments)?
            }
            (None, [Segment::Index(question)]) => self.run.answered_area(*question)?,
            (None, _) => return None,
        };
        let CoordRef::Entity(target) = area else {
            return None;
        };
        let library = self.core.library.handle.library();
        let grid = placed_grid(library, &target.area, &PlaceCtx::now(&self.core))?;
        Some((target, grid))
    }

    /// One drag of a cells pick, written into its field: it adds its
    /// block of cells, or takes it away when it began on a cell already
    /// picked. With none left the field holds the whole area.
    fn drag_cells(&mut self, press: (i32, i32), release: (i32, i32)) {
        let Some((mut target, grid)) = self.picked_cells() else {
            return;
        };
        let (Some((from, to)), Some(pick)) = (grid.block(press, release), self.screen_pick.clone())
        else {
            return;
        };
        let mut cells = target.cells.take().unwrap_or_default();
        if cells.contains(from.0, from.1) {
            cells.subtract_rect(from.0, from.1, to.0, to.1);
        } else {
            cells.union_rect(from.0, from.1, to.0, to.1);
        }
        target.cells = Some(cells).filter(|cells| !cells.is_empty());
        let wire = CoordRef::<kind::SearchArea>::Entity(target).to_wire();
        self.set_picked_coord(&pick, &wire);
    }

    /// What a cells pick draws on the desktop (`desktop-marks.md`): the
    /// block under the drag, else the whole area, to outline, and the
    /// centre of every picked cell, to mark.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(crate) fn cell_pick_marks(&self) -> Option<(DesktopRect, Vec<(i32, i32)>)> {
        let draft = self.core.platform.bridges.screen_click.draft()?;
        if draft.target != ClickTarget::Cells {
            return None;
        }
        let (target, grid) = self.picked_cells()?;
        let block = draft
            .first
            .and_then(|press| grid.block(press, draft.pointer))
            .and_then(|(from, to)| grid.rect(from, to));
        let picked = target.cells.unwrap_or_default();
        let centres = picked
            .iter()
            .filter_map(|cell| grid.rect(cell, cell).map(centre));
        Some((block.unwrap_or(grid.whole()), centres.collect()))
    }

    /// End a cells pick the run's Prompt asked for: the Prompt is gone.
    pub(crate) fn drop_prompt_pick(&mut self) {
        let prompt = run_prompt_path();
        let asked = |pick: &mut ScreenPick| pick.path.segments().starts_with(prompt.segments());
        if self.screen_pick.take_if(asked).is_some() {
            self.core.platform.bridges.screen_click.disarm();
            self.core.platform.bridges.chords.resume();
        }
    }

    /// A finished screen pick (`recording-input.md`): a point or
    /// area becomes a Temporary-program entity and goes into its
    /// field; a color sample is read at the picked spot, its
    /// failure reported on the asking form. Hotkeys resume. A pick
    /// whose form is gone changes nothing. A cells pick goes on, drag
    /// after drag, until Esc.
    pub(crate) fn poll_screen_pick(&mut self) {
        if self.screen_pick.is_none() {
            return;
        }
        let picked = loop {
            match self.core.platform.bridges.screen_click.take() {
                Some(Picked::Cells { press, release }) => self.drag_cells(press, release),
                Some(picked) => break picked,
                None => return,
            }
        };
        let Some(pick) = self.screen_pick.take() else {
            return;
        };
        self.core.platform.bridges.chords.resume();
        if pick.action.is_some() && pick.action != self.form_action().map(|action| action.id) {
            return;
        }
        match picked {
            Picked::Cancelled | Picked::Cells { .. } => {}
            Picked::Point { x, y } => {
                if let Some(wire) = self.create_temp_point(x, y) {
                    self.set_picked_coord(&pick, &wire);
                }
            }
            Picked::Area { rect, .. } => {
                if let Some(wire) = self.create_temp_area(rect) {
                    if pick.path == crate::data::tools::screen_cap_path() {
                        self.select_shot_area(&wire);
                    } else {
                        self.set_picked_coord(&pick, &wire);
                    }
                }
            }
            Picked::Color { x, y } => match self.sample_color(x, y) {
                Ok(rgb) => self.set_picked_coord(&pick, &rgb.to_string()),
                Err(error) => {
                    self.core.report.error(
                        pick.path.clone(),
                        format!("Could not sample the color: {error}"),
                    );
                }
            },
        }
    }

    fn set_picked_coord(&mut self, pick: &ScreenPick, wire: &str) {
        if let (None, [Segment::Index(question)]) = (pick.action, pick.segments.as_slice()) {
            self.run.set_answer(*question, wire);
            return;
        }
        self.edit_form_action(|action| set_coord_field(&mut action.kind, &pick.segments, wire));
    }

    /// The pixel at a picked spot, for a color sample.
    fn sample_color(&self, x: i32, y: i32) -> Result<sqyre_domain::Rgb, String> {
        let rect = sqyre_ports::DesktopRect::new(x, y, 1, 1);
        let capture = self
            .core
            .platform
            .adapters
            .capturer
            .capture(rect, sqyre_ports::Freshness::Fresh)
            .map_err(|error| error.to_string())?;
        capture
            .image
            .pixel(0, 0)
            .map(|[r, g, b]| sqyre_domain::Rgb::new(r, g, b))
            .ok_or_else(|| "the capture came back empty".to_string())
    }
}
