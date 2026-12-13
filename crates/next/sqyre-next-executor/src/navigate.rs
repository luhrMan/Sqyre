//! Navigate Select: walk an atlas's cells by chords, then select.
//!
//! The run waits for any of the action's chords: a direction steps through
//! the atlas, select presses the select input, back ends the action, and a
//! Navigate Key child's chord runs that child (ending the action when it
//! exits). Each step writes the position to the outputs and, when asked,
//! moves the pointer to the cell.

use crate::error::Failure;
use crate::run::{Flow, Frame, Runner, Step};
use crate::{ActionError, CoordError};
use sqyre_next_domain::{
    assemble_atlas_nodes, kind, ActionKind, AtlasLayout, AtlasPos, AtlasTarget, CellSelection,
    CoordRef, EntityId, EntityName, EntityRef, NavDir, NavigateSelect, PointTarget, ScalarValue,
    VariableStore,
};
use sqyre_next_ports::{ChordWait, Motion, WaitOutcome};

/// What one of the chords Navigate Select waits for does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Chord {
    Step(NavDir),
    Select,
    Back,
    /// The Navigate Key child at this index.
    Key(usize),
}

/// A variable input's value, when it names a set, non-empty variable.
fn input(vars: &VariableStore, name: &EntityName<kind::Variable>) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    let value = vars.get(name.key())?.as_display();
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_string())
}

/// The point reference of `pos`: the point itself, or the area's cell.
fn cell_ref(
    program: &EntityName<kind::Program>,
    layout: &AtlasLayout,
    pos: AtlasPos,
) -> Option<CoordRef<kind::Point>> {
    let node = layout.nodes().get(pos.node)?;
    let target = match &node.member {
        AtlasTarget::Point(name) => PointTarget::Point(EntityRef {
            program: program.clone(),
            name: name.clone(),
        }),
        AtlasTarget::SearchArea(name) => PointTarget::Cell {
            area: EntityRef {
                program: program.clone(),
                name: name.clone(),
            },
            cells: CellSelection::from_range(pos.row, pos.col, pos.row, pos.col),
        },
    };
    Some(CoordRef::entity(target))
}

impl Runner<'_> {
    fn atlas_layout(
        &self,
        nav: &NavigateSelect,
        atlas: &EntityName<kind::Atlas>,
        vars: &VariableStore,
    ) -> Result<AtlasLayout, Failure> {
        let program = self
            .coords
            .programs()
            .get(nav.program.key())
            .ok_or_else(|| CoordError::NoProgram {
                program: nav.program.clone(),
            })?;
        let found = program
            .atlases
            .get(atlas.key())
            .ok_or_else(|| CoordError::NoAtlas {
                program: nav.program.clone(),
                atlas: atlas.clone(),
            })?;
        let members: Vec<AtlasTarget> = found.enabled_members().cloned().collect();
        if members.is_empty() {
            return Err(ActionError::EmptyAtlas {
                atlas: atlas.clone(),
            }
            .into());
        }
        let area = |name: &EntityName<kind::SearchArea>| EntityRef {
            program: nav.program.clone(),
            name: name.clone(),
        };
        let point = |name: &EntityName<kind::Point>| {
            CoordRef::entity(PointTarget::Point(EntityRef {
                program: nav.program.clone(),
                name: name.clone(),
            }))
        };
        let (nodes, faults) = assemble_atlas_nodes(
            &members,
            |m| match m {
                AtlasTarget::Point(name) => self.coords.point(&point(name), vars).map(|_| (1, 1)),
                AtlasTarget::SearchArea(name) => self
                    .coords
                    .grid(&area(name), vars)
                    .map(|g| (g.rows, g.cols)),
            },
            |m| match m {
                AtlasTarget::Point(name) => self
                    .coords
                    .point(&point(name), vars)
                    .map(|(x, y)| (x, y, x.saturating_add(1), y.saturating_add(1))),
                AtlasTarget::SearchArea(name) => {
                    self.coords.grid(&area(name), vars).map(|g| g.edges)
                }
            },
        );
        if let Some(fault) = faults.into_iter().next() {
            return Err(fault.into());
        }
        Ok(AtlasLayout::new(nodes))
    }

    /// Write the position to the outputs; move the pointer there when asked.
    fn at_cell(
        &mut self,
        id: EntityId<kind::Action>,
        nav: &NavigateSelect,
        atlas: &EntityName<kind::Atlas>,
        layout: &AtlasLayout,
        pos: AtlasPos,
        frame: &mut Frame<'_>,
    ) -> Result<(), Failure> {
        let Some(node) = layout.nodes().get(pos.node) else {
            return Ok(());
        };
        let reference = cell_ref(&nav.program, layout, pos).unwrap_or_default();
        let out = &nav.outputs;
        let vars = &mut frame.vars;
        let text = |s: String| ScalarValue::String(s);
        crate::text::set_output(vars, &out.output_ref, text(reference.to_wire()));
        crate::text::set_output(vars, &out.output_atlas, text(atlas.as_str().to_string()));
        crate::text::set_output(
            vars,
            &out.output_collection,
            text(node.member.name().to_string()),
        );
        crate::text::set_output(vars, &out.output_row, ScalarValue::Int(pos.row.into()));
        crate::text::set_output(vars, &out.output_col, ScalarValue::Int(pos.col.into()));
        self.log(
            id,
            format!("At {} {},{}", node.member.name(), pos.row, pos.col),
        );
        if nav.options.move_cursor_with_nav {
            let (x, y) = self.coords.point(&reference, &frame.vars)?;
            let motion = if nav.options.smooth {
                Motion::Smooth {
                    low: 0.0,
                    high: 0.0,
                    step_delay_ms: 0,
                }
            } else {
                Motion::Jump
            };
            self.kit.services.input.move_to(x, y, motion)?;
            self.screen_changed = true;
        }
        Ok(())
    }

    pub(crate) fn navigate_select(
        &mut self,
        id: EntityId<kind::Action>,
        nav: &NavigateSelect,
        frame: &mut Frame<'_>,
    ) -> Step {
        let atlas = input(&frame.vars, &nav.inputs.atlas)
            .map(EntityName::new)
            .unwrap_or_else(|| nav.atlas.clone());
        let layout = self.atlas_layout(nav, &atlas, &frame.vars)?;
        let node = match input(&frame.vars, &nav.inputs.collection) {
            None => 0,
            Some(name) => layout
                .find_name(&name)
                .ok_or_else(|| ActionError::NotInAtlas {
                    atlas: atlas.clone(),
                })?,
        };
        let start = &layout.nodes()[node];
        let cell = |name, rows: i32| -> Result<i32, Failure> {
            Ok(match input(&frame.vars, name) {
                None => 1,
                Some(v) => crate::text::int(&ScalarValue::String(v), &frame.vars)?,
            }
            .clamp(1, rows.max(1)))
        };
        let mut pos = AtlasPos {
            node,
            row: cell(&nav.inputs.row, start.rows)?,
            col: cell(&nav.inputs.col, start.cols)?,
        };
        self.at_cell(id, nav, &atlas, &layout, pos, frame)?;

        let hold = nav.options.hold_repeat;
        let mut chords: Vec<(ChordWait, Chord)> = Vec::new();
        let mut bind = |keys: &[sqyre_next_domain::Key], hold_repeat: bool, chord: Chord| {
            if !keys.is_empty() {
                chords.push((
                    ChordWait {
                        keys: keys.to_vec(),
                        hold_repeat,
                    },
                    chord,
                ));
            }
        };
        let c = &nav.chords;
        bind(&c.up, hold, Chord::Step(NavDir::Up));
        bind(&c.down, hold, Chord::Step(NavDir::Down));
        bind(&c.left, hold, Chord::Step(NavDir::Left));
        bind(&c.right, hold, Chord::Step(NavDir::Right));
        bind(&c.select, false, Chord::Select);
        bind(&c.back, false, Chord::Back);
        for (i, child) in nav.subactions.iter().enumerate() {
            if let ActionKind::NavigateKey(key) = &child.kind {
                if !child.flags.disabled {
                    bind(&key.chord, false, Chord::Key(i));
                }
            }
        }
        if chords.is_empty() {
            return Err(ActionError::NoNavChords.into());
        }
        let waits: Vec<ChordWait> = chords.iter().map(|(w, _)| w.clone()).collect();
        loop {
            let s = &self.kit.services;
            let index = match s
                .waiter
                .wait_for_chord(&waits, nav.options.pass_through, &s.stop)?
            {
                WaitOutcome::Done(index) if !self.stopped() => index,
                _ => return Ok(Flow::Stopped),
            };
            let Some((_, chord)) = chords.get(index) else {
                continue;
            };
            match *chord {
                Chord::Step(dir) => {
                    pos = layout.step(pos, dir, nav.options.wrap_edges);
                    self.at_cell(id, nav, &atlas, &layout, pos, frame)?;
                }
                Chord::Select => {
                    self.log(id, "Select");
                    return self.press(id, nav.select, frame);
                }
                Chord::Back => {
                    self.log(id, "Back");
                    return Ok(Flow::Next);
                }
                Chord::Key(i) => {
                    let child = &nav.subactions[i];
                    let ActionKind::NavigateKey(key) = &child.kind else {
                        continue;
                    };
                    self.log(id, format!("Navigate Key {}", child.display_name()));
                    match self.pass(&key.subactions, frame)? {
                        None => {}
                        Some(Flow::Stopped) => return Ok(Flow::Stopped),
                        Some(_) => return Ok(Flow::Next),
                    }
                    if key.exit {
                        return Ok(Flow::Next);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
