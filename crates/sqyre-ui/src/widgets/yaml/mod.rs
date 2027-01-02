//! The editor of a macro's YAML (`fields.md`): coloured, its lines numbered,
//! offering what may stand at the text cursor.

mod context;
mod highlight;

use std::ops::Range;
use std::sync::Arc;

use sqyre_domain::{reads_as_itself, EntityKind};

use super::combo::{Offer, Suggestion};
use super::multiline::{self, Completes, LineMarks, Look};
use super::text_edit::Variables;
use crate::view::RefOption;
use context::{Enter, Typed, Wanted, INDENT};

/// Edit the macro document `value` in the room that is left, which the box
/// fills and scrolls in. `named` lists the entities of a kind, `lines` the
/// lines with a problem. Returns whether it changed.
pub(crate) fn yaml_edit(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut String,
    variables: Variables<'_>,
    named: &dyn Fn(EntityKind) -> Arc<[RefOption]>,
    lines: LineMarks<'_>,
) -> bool {
    let job = |ui: &egui::Ui, text: &str| highlight::job(ui, text, &variables);
    let look = Look {
        fills: true,
        numbered: true,
        job: Some(&job),
        lines,
        ..Look::new(variables.theme, FEWEST_ROWS)
    };
    let offer = |text: &str, cursor: usize| {
        multiline::at_offer(text, cursor, variables.names)
            .or_else(|| {
                let offer = multiline::brace_offer(text, cursor, variables.names)?;
                let opens = context::starts_value(text, offer.range.start);
                (!opens).then_some(offer)
            })
            .or_else(|| offer(text, cursor, variables.names, named))
    };
    let completes = Completes {
        offer: &offer,
        keys: Some(&indent_keys),
    };
    multiline::completing(ui, label, value, &look, &completes)
}

/// How many lines the box shows at least, however little room there is.
const FEWEST_ROWS: usize = 3;

/// The names, keys or words that fit what is typed at the text cursor.
fn offer(
    text: &str,
    cursor: usize,
    variables: &[String],
    named: &dyn Fn(EntityKind) -> Arc<[RefOption]>,
) -> Option<Offer> {
    let Typed { range, wanted } = context::typed_at(text, cursor)?;
    let typed = &text[range.clone()];
    let quote = context::opening_quote(typed);
    let query = typed.trim_start_matches(['"', '\'']);
    // A quote after the cursor closes the one before the name.
    let closed = quote.filter(|quote| text[cursor..].starts_with(*quote));
    let word = |word: &str| Suggestion {
        label: word.to_string(),
        insert: word.to_string(),
        goes_on: false,
    };
    let name = |label: &str, name: &str| Suggestion {
        label: label.to_string(),
        insert: match closed {
            Some(quote) => format!("{quote}{}", escaped(name, quote)),
            None => quoted(name),
        },
        goes_on: false,
    };
    let all: Vec<Suggestion> = match wanted {
        Wanted::Words(words) => words.into_iter().map(word).collect(),
        Wanted::Keys(keys) => {
            let key = |key: &str| Suggestion {
                insert: format!("{key}: "),
                goes_on: true,
                ..word(key)
            };
            keys.into_iter().map(key).collect()
        }
        Wanted::Entity(kind) => {
            let options = named(kind);
            let options = options.iter();
            options.map(|one| name(&one.label, &one.wire)).collect()
        }
        Wanted::Variable => variables.iter().map(|one| name(one, one)).collect(),
    };
    Offer::matching(range, query, all)
}

/// `name` as YAML text, in quotes where it would read as something else.
fn quoted(name: &str) -> String {
    if reads_as_itself(name) {
        return name.to_string();
    }
    format!("\"{}\"", escaped(name, '"'))
}

/// `name` as it is written between two of `quote`.
fn escaped(name: &str, quote: char) -> String {
    if quote == '\'' {
        return name.replace('\'', "''");
    }
    let mut text = String::new();
    for c in name.chars() {
        match c {
            '\\' | '"' => text.extend(['\\', c]),
            c if c.is_control() => text.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => text.push(c),
        }
    }
    text
}

/// Enter indents the new line as its place asks; Tab moves lines in, with
/// Shift out. Returns the selection after one of them was pressed.
fn indent_keys(ui: &egui::Ui, text: &mut String, selected: Range<usize>) -> Option<Range<usize>> {
    use egui::{Key, Modifiers};
    // With Shift first: a key asked for without it matches both.
    let pressed = |modifiers, key| ui.input_mut(|input| input.consume_key(modifiers, key));
    if pressed(Modifiers::SHIFT, Key::Tab) {
        return Some(context::shift_lines(text, selected, true));
    }
    if pressed(Modifiers::NONE, Key::Tab) {
        if !selected.is_empty() {
            return Some(context::shift_lines(text, selected, false));
        }
        text.insert_str(selected.start, INDENT);
        let after = selected.start + INDENT.len();
        return Some(after..after);
    }
    if !pressed(Modifiers::NONE, Key::Enter) {
        return None;
    }
    text.replace_range(selected.clone(), "");
    let after = match context::enter_at(text, selected.start) {
        Enter::Insert(new) => {
            text.insert_str(selected.start, &new);
            selected.start + new.len()
        }
        Enter::LeaveList { from, indent } => {
            text.replace_range(from..selected.start, &" ".repeat(indent));
            from + indent
        }
    };
    Some(after..after)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offered(text: &str) -> Vec<String> {
        let cursor = text.find('|').expect("a cursor");
        let text = text.replacen('|', "", 1);
        let named = |_| {
            let option = |name: &str| RefOption::new(name, name);
            Arc::from([option("Shop~Health potion"), option("Shop~Stone: big")])
        };
        let offer = offer(&text, cursor, &["score".to_string()], &named);
        let take = |offer: Offer| {
            let one = |suggestion: Suggestion| {
                let mut after = text.clone();
                after.replace_range(offer.range.clone(), &suggestion.insert);
                after.lines().last().unwrap_or_default().trim().to_string()
            };
            offer.list.into_iter().map(one).collect()
        };
        offer.map(take).unwrap_or_default()
    }

    /// What is picked takes the place of what was typed, in quotes where
    /// YAML asks for them (`fields.md`).
    #[test]
    fn a_pick_replaces_what_was_typed() {
        let search = "root:\n  type: loop\n  subactions:\n  - type: imagesearch\n";
        let target = format!("{search}    targets:\n    - ");
        assert_eq!(offered(&format!("{target}pot|")), ["- Shop~Health potion"]);
        assert_eq!(
            offered(&format!("{target}stone|")),
            ["- \"Shop~Stone: big\""]
        );
        assert_eq!(
            offered(&format!("{target}\"pot|\"")),
            ["- \"Shop~Health potion\""]
        );
        assert_eq!(
            offered(&format!("{search}  - type: wai|")),
            ["- type: wait"]
        );
        assert_eq!(offered(&format!("{search}    toler|"))[0], "tolerance:");
        assert!(
            offered(&format!("{search}  - type: wait|")).is_empty(),
            "a whole word leaves Enter alone"
        );
    }

    #[test]
    fn a_name_that_reads_as_something_else_is_quoted() {
        for name in ["", " a", "a: b", "12", "true", "- a", "~", "0x1F", "a\nb"] {
            assert!(quoted(name).starts_with('"'), "{name:?}");
        }
        assert_eq!(quoted("\"hi\": a"), "\"\\\"hi\\\": a\"");
        assert_eq!(quoted("a\nb"), "\"a\\u000ab\"");
        assert_eq!(quoted("Shop~Potion 2"), "Shop~Potion 2");
    }
}
