//! Picks made on the desktop for a field: a point, an area, a colour or a
//! search area's cells (`recording-input.md`).

#[cfg(test)]
mod tests;

use sqyre_bridges::{ClickTarget, Picked};
use sqyre_domain::{kind, Action, AreaTarget, CoordRef, EntityId, Rgb};
use sqyre_ui::{Path, Segment};
#[cfg(any(target_os = "linux", target_os = "windows"))]
use {sqyre_domain::CellSelection, sqyre_ports::DesktopRect};

use super::temporary;
use crate::core::Core;
use crate::field_path::{area_field_at, coord_target_at, FieldEdit, FieldValue};
use crate::forms::ACTION_FORM;
use crate::placement::{placed_grid, PlaceCtx, PlacedGrid};
use crate::view::overlays::run_prompt_path;

type AreaRef = CoordRef<kind::SearchArea>;

/// The screen pick, while one is armed. The action whose form is open and
/// the area a run's Prompt has as its answer are told to it.
#[derive(Default)]
pub(super) struct ScreenPicker {
    armed: Option<Armed>,
}

struct Armed {
    asker: Asker,
    /// The full walk path of what asked, for error reports there.
    path: Path,
    /// Whether no drag of a cells pick has landed yet.
    fresh: bool,
}

/// What a pick was armed from.
enum Asker {
    /// A field of an action's form: its walk segments below that.
    Form {
        action: EntityId<kind::Action>,
        segments: Vec<Segment>,
    },
    /// A question of a run's Prompt.
    Prompt(usize),
    ScreenCap,
}

/// What was picked, as wire text, and where it goes.
pub(crate) enum Answer {
    /// Into the form on show.
    Field(FieldEdit),
    /// To a question of the run's Prompt.
    Prompt { question: usize, wire: String },
    /// To Screen Cap.
    ShotArea(String),
}

impl Asker {
    fn answer(&self, wire: String) -> Answer {
        match self {
            Self::Form { segments, .. } => Answer::Field(FieldEdit {
                segments: segments.clone(),
                value: FieldValue::Place(wire),
            }),
            Self::Prompt(question) => Answer::Prompt {
                question: *question,
                wire,
            },
            Self::ScreenCap => Answer::ShotArea(wire),
        }
    }
}

impl ScreenPicker {
    /// Arm a pick for the field at `path`: a coord or color
    /// field (the last segment is its button's `pick-screen`), or a
    /// search area's cells (`pick-cells`), in `form` or a
    /// run's Prompt (`recording-input.md`).
    pub(super) fn arm_for(&mut self, core: &Core, form: Option<&Action>, path: &Path) {
        let segments = path.segments();
        let Some((button, field_path)) = segments.split_last() else {
            return;
        };
        let cells = *button == Segment::Field("pick-cells");
        let (asker, target) =
            if let (Some(rest), Some(action)) = (field_path.strip_prefix(ACTION_FORM), form) {
                let Some(target) = coord_target_at(&action.kind, rest) else {
                    return;
                };
                let asker = Asker::Form {
                    action: action.id,
                    segments: rest.to_vec(),
                };
                (asker, if cells { ClickTarget::Cells } else { target })
            } else if let Some([Segment::Index(question)]) =
                field_path.strip_prefix(run_prompt_path().segments())
            {
                (Asker::Prompt(*question), ClickTarget::Cells)
            } else {
                return;
            };
        self.arm(core, asker, target, path);
    }

    /// Arm a pick of Screen Cap's area, its two corners.
    pub(super) fn arm_for_shot(&mut self, core: &Core, path: &Path) {
        self.arm(core, Asker::ScreenCap, ClickTarget::Area, path);
    }

    /// The grab takes the desktop until the pick finishes, and macro
    /// hotkeys suspend.
    fn arm(&mut self, core: &Core, asker: Asker, target: ClickTarget, path: &Path) {
        core.platform.bridges.chords.suspend();
        core.platform.bridges.screen_click.arm(target);
        self.armed = Some(Armed {
            asker,
            path: path.clone(),
            fresh: true,
        });
    }

    pub(super) fn is_armed(&self) -> bool {
        self.armed.is_some()
    }

    /// The question of the run's Prompt that is picked for.
    pub(super) fn question(&self) -> Option<usize> {
        match self.armed.as_ref()?.asker {
            Asker::Prompt(question) => Some(question),
            Asker::Form { .. } | Asker::ScreenCap => None,
        }
    }

    /// The search area whose cells are being picked, as its field has
    /// it now, and its grid on the desktop.
    fn cells(
        &self,
        core: &Core,
        form: Option<&Action>,
        answered: Option<AreaRef>,
    ) -> Option<(AreaTarget, PlacedGrid)> {
        let area = match &self.armed.as_ref()?.asker {
            Asker::Form { action, segments } => {
                let form = form.filter(|form| form.id == *action)?;
                area_field_at(&form.kind, segments)?
            }
            Asker::Prompt(_) => answered?,
            Asker::ScreenCap => return None,
        };
        let CoordRef::Entity(target) = area else {
            return None;
        };
        let library = core.library.handle.library();
        let grid = placed_grid(library, &target.area, &PlaceCtx::now(core))?;
        Some((target, grid))
    }

    /// The area one drag of a cells pick leaves in its field: it adds its
    /// block of cells, or takes it away when it began on a cell already
    /// picked. With none left the field holds the whole area. A pick that
    /// begins with every cell picked begins from none: its grid stands
    /// open on the whole area.
    fn dragged(
        &mut self,
        core: &Core,
        form: Option<&Action>,
        answered: Option<AreaRef>,
        press: (i32, i32),
        release: (i32, i32),
    ) -> Option<Answer> {
        let (mut target, grid) = self.cells(core, form, answered)?;
        let (from, to) = grid.block(press, release)?;
        let mut cells = target.cells.take().unwrap_or_default();
        let fresh = std::mem::take(&mut self.armed.as_mut()?.fresh);
        if fresh && grid.is_every_cell(&cells) {
            cells = CellSelection::default();
        }
        if cells.contains(from.0, from.1) {
            cells.subtract_rect(from.0, from.1, to.0, to.1);
        } else {
            cells.union_rect(from.0, from.1, to.0, to.1);
        }
        target.cells = Some(cells).filter(|cells| !cells.is_empty());
        let asker = &self.armed.as_ref()?.asker;
        Some(asker.answer(AreaRef::Entity(target).to_wire()))
    }

    /// What a cells pick draws on the desktop (`desktop-marks.md`): the
    /// block under the drag, else the whole area, to outline, and the
    /// picked cells, as few blocks, to fill.
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    pub(super) fn cell_marks(
        &self,
        core: &Core,
        form: Option<&Action>,
        answered: Option<AreaRef>,
    ) -> Option<(DesktopRect, Vec<DesktopRect>)> {
        let draft = core.platform.bridges.screen_click.draft()?;
        if draft.target != ClickTarget::Cells {
            return None;
        }
        let (target, grid) = self.cells(core, form, answered)?;
        let block = draft
            .first
            .and_then(|press| grid.block(press, draft.pointer))
            .and_then(|(from, to)| grid.rect(from, to));
        // A reference may keep cells its grid no longer has.
        let mut picked = CellSelection::default();
        for (row, col) in target.cells.unwrap_or_default().iter() {
            if grid.rect((row, col), (row, col)).is_some() {
                picked.insert(row, col);
            }
        }
        let blocks = picked.blocks().into_iter();
        let fills = blocks.filter_map(|(from, to)| grid.rect(from, to));
        Some((block.unwrap_or(grid.whole()), fills.collect()))
    }

    /// End a pick the run's Prompt asked for: the Prompt is gone.
    pub(super) fn drop_prompt_pick(&mut self, core: &Core) {
        if self.question().is_some() {
            self.armed = None;
            core.platform.bridges.screen_click.disarm();
            core.platform.bridges.chords.resume();
        }
    }

    /// The next thing picked (`recording-input.md`), to be put where it
    /// goes before the one after is asked for. A finished pick's point or
    /// area becomes a Temporary-program entity; a color
    /// sample is read at the picked spot, its failure reported on the
    /// asking form. Hotkeys resume. A pick whose form is gone changes
    /// nothing. A cells pick goes on, drag after drag, until Esc.
    pub(super) fn poll(
        &mut self,
        core: &mut Core,
        form: Option<&Action>,
        answered: Option<AreaRef>,
    ) -> Option<Answer> {
        while self.is_armed() {
            let picked = core.platform.bridges.screen_click.take()?;
            if let Picked::Cells { press, release } = picked {
                let dragged = self.dragged(core, form, answered.clone(), press, release);
                if dragged.is_some() {
                    return dragged;
                }
                continue;
            }
            let Armed { asker, path, .. } = self.armed.take()?;
            core.platform.bridges.chords.resume();
            if let Asker::Form { action, .. } = &asker {
                if form.is_none_or(|form| form.id != *action) {
                    return None;
                }
            }
            let wire = match picked {
                Picked::Cancelled | Picked::Cells { .. } => None,
                Picked::Point { x, y } => temporary::create_point(core, x, y),
                Picked::Area { rect, .. } => temporary::create_area(core, rect),
                Picked::Color { x, y } => match sample_color(core, x, y) {
                    Ok(rgb) => Some(rgb.to_string()),
                    Err(error) => {
                        let problem = format!("Could not sample the color: {error}");
                        core.report.error(path, problem);
                        None
                    }
                },
            };
            return wire.map(|wire| asker.answer(wire));
        }
        None
    }
}

/// The pixel at a picked spot, for a color sample.
fn sample_color(core: &Core, x: i32, y: i32) -> Result<Rgb, String> {
    let rect = sqyre_ports::DesktopRect::new(x, y, 1, 1);
    let capturer = &core.platform.adapters.capturer;
    let capture = capturer
        .capture(rect, sqyre_ports::Freshness::Fresh)
        .map_err(|error| error.to_string())?;
    let pixel = capture.image.pixel(0, 0);
    pixel
        .map(|[r, g, b]| Rgb::new(r, g, b))
        .ok_or_else(|| "the capture came back empty".to_string())
}
