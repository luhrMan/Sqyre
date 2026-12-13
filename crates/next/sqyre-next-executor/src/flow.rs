//! For Each Row and For Each Cell: loops over lines and grid cells.

use crate::coords::{center, Coords};
use crate::error::Failure;
use crate::run::{Flow, Frame, Runner, Step};
use crate::ActionError;
use sqyre_next_domain::{
    kind, EntityId, ForEachCell, ForEachRow, ListColumn, ScalarValue, FOREACH_CELL_BUILTIN_BOTTOM,
    FOREACH_CELL_BUILTIN_COL, FOREACH_CELL_BUILTIN_COUNT, FOREACH_CELL_BUILTIN_LEFT,
    FOREACH_CELL_BUILTIN_RIGHT, FOREACH_CELL_BUILTIN_ROW, FOREACH_CELL_BUILTIN_TOP,
    FOREACH_CELL_BUILTIN_X, FOREACH_CELL_BUILTIN_Y, FOREACH_ROW_BUILTIN_ROW,
    FOREACH_ROW_BUILTIN_ROW_COUNT,
};
use std::path::Path;

/// A source's lines: its text, or the file it names under the variables
/// folder; trailing blank lines dropped, and every blank line when asked.
fn source_lines(col: &ListColumn, dir: Option<&Path>) -> Result<Vec<String>, Failure> {
    let mut lines = if col.is_file {
        crate::files::read_lines(dir, &col.source)?
    } else {
        crate::files::lines(&col.source)
    };
    if col.skip_blank_lines {
        lines.retain(|l| !l.trim().is_empty());
    }
    Ok(lines)
}

/// A row bound, or `default` when it is left empty.
fn bound(v: &ScalarValue, default: i64, frame: &Frame<'_>) -> Result<i64, Failure> {
    let set = match v {
        ScalarValue::Null => false,
        ScalarValue::String(s) => !s.trim().is_empty(),
        _ => true,
    };
    if !set {
        return Ok(default);
    }
    Ok(i64::from(crate::text::int(v, &frame.vars)?))
}

impl Runner<'_> {
    /// Run the children once per line of the first source, from the start
    /// row to the end row (1-based, both kept inside the lines). Each source
    /// writes its line to its variable; every other source must have at
    /// least as many lines as the first.
    pub(crate) fn for_each_row(
        &mut self,
        id: EntityId<kind::Action>,
        each: &ForEachRow,
        frame: &mut Frame<'_>,
    ) -> Step {
        if each.sources.is_empty() {
            return Err(ActionError::NoRowSource.into());
        }
        let dir = self.kit.services.variables_dir.as_deref();
        let loaded = each
            .sources
            .iter()
            .map(|col| source_lines(col, dir))
            .collect::<Result<Vec<_>, _>>()?;
        let need = loaded[0].len();
        if let Some((index, short)) = loaded.iter().enumerate().find(|(_, l)| l.len() < need) {
            return Err(ActionError::ShortRowSource {
                index: index + 1,
                lines: short.len(),
                need,
            }
            .into());
        }
        let rows = i64::try_from(need).unwrap_or(i64::MAX);
        let start = bound(&each.start_row, 1, frame)?.max(1);
        let end = bound(&each.end_row, rows, frame)?.min(rows);
        if start > end {
            self.log(id, format!("No rows in {start} to {end} of {rows}"));
            return Ok(Flow::Next);
        }
        for row in start..=end {
            if self.stopped() {
                return Ok(Flow::Stopped);
            }
            self.progress(frame, id, (row - 1) as f64 / rows as f64);
            let i = (row - 1) as usize;
            for (col, lines) in each.sources.iter().zip(&loaded) {
                crate::text::set_output(
                    &mut frame.vars,
                    &col.output_var,
                    ScalarValue::String(lines[i].clone()),
                );
            }
            frame
                .vars
                .set(FOREACH_ROW_BUILTIN_ROW, ScalarValue::Int(row));
            frame
                .vars
                .set(FOREACH_ROW_BUILTIN_ROW_COUNT, ScalarValue::Int(rows));
            self.log(id, format!("Row {row} of {rows}"));
            if let Some(end) = self.pass(&each.subactions, frame)? {
                return Ok(end);
            }
        }
        Ok(Flow::Next)
    }

    /// Run the children once per selected cell, in selection order, with
    /// the cell's centre, row, column and edges in the builtins.
    pub(crate) fn for_each_cell(
        &mut self,
        id: EntityId<kind::Action>,
        each: &ForEachCell,
        frame: &mut Frame<'_>,
    ) -> Step {
        let target = Coords::target(&each.cells, &frame.vars, "search area")?;
        let cells = target.cells.as_ref().ok_or(ActionError::NoCells)?;
        let grid = self.coords.grid(&target.area, &frame.vars)?;
        let count = cells.iter().count();
        for (index, (row, col)) in cells.iter().enumerate() {
            if self.stopped() {
                return Ok(Flow::Stopped);
            }
            self.progress(frame, id, index as f64 / count as f64);
            let edges = grid.cells(&target.area.name, (row, col, row, col))?;
            let (x, y) = center(edges);
            let int = |v: i32| ScalarValue::Int(i64::from(v));
            let vars = &mut frame.vars;
            vars.set(FOREACH_CELL_BUILTIN_X, int(x));
            vars.set(FOREACH_CELL_BUILTIN_Y, int(y));
            vars.set(FOREACH_CELL_BUILTIN_ROW, int(row));
            vars.set(FOREACH_CELL_BUILTIN_COL, int(col));
            vars.set(FOREACH_CELL_BUILTIN_COUNT, ScalarValue::Int(count as i64));
            vars.set(FOREACH_CELL_BUILTIN_LEFT, int(edges.0));
            vars.set(FOREACH_CELL_BUILTIN_TOP, int(edges.1));
            vars.set(FOREACH_CELL_BUILTIN_RIGHT, int(edges.2));
            vars.set(FOREACH_CELL_BUILTIN_BOTTOM, int(edges.3));
            self.log(id, format!("Cell {row},{col} ({} of {count})", index + 1));
            if let Some(end) = self.pass(&each.subactions, frame)? {
                return Ok(end);
            }
        }
        Ok(Flow::Next)
    }
}

#[cfg(test)]
mod tests;
