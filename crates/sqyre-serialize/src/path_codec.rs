//! A mouse path's file: CSV, a header line, then one step per line.

use sqyre_domain::{PathStep, TrackError};
use std::fmt::Write;

const HEADER: &str = "ms,dx,dy";

/// `steps` as the text of a mouse path's file.
pub fn encode_path_steps(steps: &[PathStep]) -> String {
    let mut text = format!("{HEADER}\n");
    for PathStep { ms, dx, dy } in steps {
        writeln!(text, "{ms},{dx},{dy}").expect("writing to a String does not fail");
    }
    text
}

/// The steps in the text of a mouse path's file. All of it must read: a path
/// with a step left out would end somewhere else.
pub fn decode_path_steps(text: &str) -> Result<Vec<PathStep>, TrackError> {
    let mut lines = text.lines();
    if lines.next() != Some(HEADER) {
        return Err(TrackError::Header { expected: HEADER });
    }
    lines
        .enumerate()
        // Counted from 1, and the header is line 1.
        .map(|(i, line)| step(line).ok_or(TrackError::Line { line: i + 2 }))
        .collect()
}

fn step(line: &str) -> Option<PathStep> {
    let mut numbers = line.split(',');
    let step = PathStep {
        ms: numbers.next()?.parse().ok()?,
        dx: numbers.next()?.parse().ok()?,
        dy: numbers.next()?.parse().ok()?,
    };
    numbers.next().is_none().then_some(step)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_read_back_as_written() {
        let steps = [
            PathStep {
                ms: 0,
                dx: 3,
                dy: -1,
            },
            PathStep {
                ms: u32::MAX,
                dx: i32::MIN,
                dy: i32::MAX,
            },
        ];
        assert_eq!(
            decode_path_steps(&encode_path_steps(&steps)).unwrap(),
            steps
        );
        assert_eq!(decode_path_steps(&encode_path_steps(&[])).unwrap(), []);
        assert_eq!(decode_path_steps("ms,dx,dy\r\n8,3,1\r\n").unwrap().len(), 1);
    }

    #[test]
    fn a_line_that_is_not_a_step_is_named() {
        for bad in ["8,3", "8,3,1,0", "-8,3,1", "8,3.5,1", "", "8,x,1"] {
            let text = format!("ms,dx,dy\n0,0,0\n{bad}\n9,9,9\n");
            assert_eq!(
                decode_path_steps(&text),
                Err(TrackError::Line { line: 3 }),
                "{bad:?}"
            );
        }
        for no_header in ["", "0,0,0\n"] {
            assert!(matches!(
                decode_path_steps(no_header),
                Err(TrackError::Header { .. })
            ));
        }
    }
}
