//! The colours of a macro document's text.

use std::ops::Range;

use egui::text::{LayoutJob, TextFormat};
use sqyre_domain::reads_as_literal;

use super::super::text_edit::{append_runs, Chips, Variables};
use super::context::{opening_quote, Line};
use crate::shell::to_egui_color;

/// What a run of the text is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Plain,
    /// A `-` or `:`, or a comment.
    Quiet,
    Key,
    /// Quoted, or one of the lines of a text.
    Text,
    /// A number, `true`, `false` or `null`.
    Literal,
}

/// The parts of `line`, one after the other from its start to its end.
fn parts(line: &str) -> Vec<(Range<usize>, Part)> {
    let parsed = Line::parse(line);
    let mut parts = vec![(0..parsed.col, Part::Quiet)];
    let mut from = parsed.col;
    if let Some(key) = parsed.key() {
        let colon = from + key.len();
        parts.push((from..colon, Part::Key));
        parts.push((colon..colon + 1, Part::Quiet));
        from = colon + 1;
    }
    let rest = &line[from..];
    let start = from + rest.len() - rest.trim_start().len();
    parts.push((from..start, Part::Plain));
    let value = &line[start..];
    let quote = opening_quote(value);
    let end = match quote {
        Some(quote) => value[1..].find(quote).map(|close| close + 2),
        None if value.starts_with('#') => Some(0),
        None => value.find(" #"),
    };
    let end = start + end.unwrap_or(value.len());
    let part = match line[start..end].trim_end() {
        _ if quote.is_some() => Part::Text,
        word if reads_as_literal(word) => Part::Literal,
        _ => Part::Plain,
    };
    parts.push((start..end, part));
    parts.push((end..line.len(), Part::Quiet));
    parts.retain(|(range, _)| !range.is_empty());
    parts
}

/// `text` as it is shown, its variables as chips in their colours
/// (`fields.md`).
pub(super) fn job(ui: &egui::Ui, text: &str, variables: &Variables<'_>) -> LayoutJob {
    let font = egui::TextStyle::Monospace.resolve(ui.style());
    let palette = variables.theme.palette();
    let format = |part| {
        let color = match part {
            Part::Plain => palette.text,
            Part::Quiet => palette.text_muted,
            Part::Key => palette.small_accent_text(),
            Part::Text => palette.success,
            Part::Literal => palette.syntax_literal,
        };
        TextFormat::simple(font.clone(), to_egui_color(color))
    };
    let mut job = LayoutJob::default();
    // The column of the key whose text the lines further in are.
    let mut text_of: Option<usize> = None;
    for line in text.split_inclusive('\n') {
        let content = line.trim_end_matches('\n');
        let parsed = Line::parse(content);
        let indent = content.len() - content.trim_start_matches(' ').len();
        text_of = text_of.filter(|col| content.trim().is_empty() || indent > *col);
        let parts = if text_of.is_some() {
            vec![(0..content.len(), Part::Text)]
        } else {
            text_of = parsed.opens_text().then_some(match parsed.key() {
                Some(_) => parsed.col,
                None => indent,
            });
            parts(content)
        };
        for (range, part) in parts {
            let run = &content[range];
            // A key names no variable, and `{` at a value's start opens a
            // mapping.
            let plain = matches!(part, Part::Quiet | Part::Key)
                || (part == Part::Plain && run.starts_with('{'));
            if plain {
                job.append(run, 0.0, format(part));
                continue;
            }
            append_runs(&mut job, run, &format(part), Some(variables), Chips::Filled);
        }
        job.append(&line[content.len()..], 0.0, format(Part::Plain));
    }
    job
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(line: &str) -> Vec<(&str, Part)> {
        let parts = parts(line).into_iter();
        parts.map(|(range, part)| (&line[range], part)).collect()
    }

    #[test]
    fn each_part_of_a_line_is_told_apart() {
        use Part::{Key, Literal, Plain, Quiet, Text};
        let cases: [(&str, &[(&str, Part)]); 6] = [
            (
                "  - count: 5",
                &[
                    ("  - ", Quiet),
                    ("count", Key),
                    (":", Quiet),
                    (" ", Plain),
                    ("5", Literal),
                ],
            ),
            (
                "a: \"b # c\" # d",
                &[
                    ("a", Key),
                    (":", Quiet),
                    (" ", Plain),
                    ("\"b # c\"", Text),
                    (" # d", Quiet),
                ],
            ),
            ("# only: this", &[("# only: this", Quiet)]),
            ("- Shop~Potion", &[("- ", Quiet), ("Shop~Potion", Plain)]),
            ("C:\\games", &[("C:\\games", Plain)]),
            ("", &[]),
        ];
        for (line, want) in cases {
            assert_eq!(shown(line), want, "{line:?}");
        }
    }

    /// The colours change nothing of the text, and tell a variable and the
    /// lines of a text apart.
    #[test]
    fn the_shown_text_is_the_text() {
        let theme = sqyre_theme::Theme::brand();
        let names = ["score".to_string()];
        let variables = Variables {
            names: &names,
            theme: &theme,
        };
        let text = "a: |-\n  b: 1\n\n  é {score}\nc: {x: 1}\n# end\n\n";
        egui::Context::default()
            .run_ui(egui::RawInput::default(), |ui| {
                let job = job(ui, text, &variables);
                assert_eq!(job.text, text);
                let format = |of: &str| {
                    let at = text.find(of).expect(of);
                    let covers = |range: &Range<usize>| range.contains(&at);
                    let mut sections = job.sections.iter();
                    let held = |s: &&egui::text::LayoutSection| {
                        covers(&(s.byte_range.start.0..s.byte_range.end.0))
                    };
                    sections.find(held).expect(of).format.clone()
                };
                let palette = theme.palette();
                assert_eq!(format("b: 1").color, to_egui_color(palette.success));
                assert_eq!(format("{score}").background, to_egui_color(palette.var_ref));
                assert_eq!(
                    format("c:").color,
                    to_egui_color(palette.small_accent_text())
                );
                assert_eq!(format("{x").background, egui::Color32::TRANSPARENT);
            })
            .drop_without_applying_deltas();
    }
}
