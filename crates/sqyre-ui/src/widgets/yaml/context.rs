//! What the text cursor stands in, in a macro document: which mapping or
//! list, what belongs there by the field tables, and how far a new line is
//! indented.
//!
//! Reads block YAML indented with spaces, whose lists may stand at their
//! key's column, as Sqyre writes them, or further in. In anything else,
//! such as `{…}` or a text over several lines, it knows nothing to offer.

use std::ops::Range;

use sqyre_domain::{ActionFlags, ActionType, EntityKind, FieldKind, FieldSpec, Fields, Macro};

/// One step in. YAML forbids tabs.
pub(super) const INDENT: &str = "  ";

/// What may stand at the text cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Wanted {
    /// One of these words, as a value.
    Words(Vec<&'static str>),
    /// One of the keys the mapping does not have yet, in the form's order.
    Keys(Vec<&'static str>),
    /// The name of an entity of this kind.
    Entity(EntityKind),
    /// The name of a variable.
    Variable,
}

/// What is being typed at the text cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Typed {
    /// Where it is, in bytes.
    pub(super) range: Range<usize>,
    pub(super) wanted: Wanted,
}

/// The quote that `value` starts with.
pub(super) fn opening_quote(value: &str) -> Option<char> {
    value.chars().next().filter(|c| matches!(c, '"' | '\''))
}

/// One line of the text.
#[derive(Debug, Clone, Copy)]
pub(super) struct Line<'a> {
    indent: usize,
    /// Whether it starts a list's item (`- …`).
    dash: bool,
    /// The byte its key or value starts at, after any `- `.
    pub(super) col: usize,
    pub(super) body: &'a str,
}

impl<'a> Line<'a> {
    pub(super) fn parse(raw: &'a str) -> Self {
        let unindented = raw.trim_start_matches(' ');
        let indent = raw.len() - unindented.len();
        let item = unindented.strip_prefix('-');
        let item = item.filter(|rest| rest.is_empty() || rest.starts_with(' '));
        let body = item.unwrap_or(unindented).trim_start_matches(' ');
        Self {
            indent,
            dash: item.is_some(),
            col: raw.len() - body.len(),
            body: body.trim_end(),
        }
    }

    fn is_blank(&self) -> bool {
        (self.body.is_empty() && !self.dash) || self.body.starts_with('#')
    }

    /// The key, when the line is `key:` or `key: value`.
    pub(super) fn key(&self) -> Option<&'a str> {
        let end = match self.body.find(": ") {
            Some(end) => end,
            None => self.body.strip_suffix(':')?.len(),
        };
        let key = &self.body[..end];
        let plain = !key.is_empty() && !key.starts_with(['"', '\'', '#', '{', '[']);
        plain.then_some(key)
    }

    /// The value after the key, without a comment that stands in its place.
    fn value(&self) -> &'a str {
        let value = self
            .key()
            .map_or("", |key| self.body[key.len() + 1..].trim());
        if value.starts_with('#') {
            ""
        } else {
            value
        }
    }

    /// Whether the lines further in are the value of its key.
    fn opens_block(&self) -> bool {
        self.key().is_some() && self.value().is_empty()
    }

    /// Whether the lines further in are a text (`|` or `>`).
    pub(super) fn opens_text(&self) -> bool {
        let value = self.key().map_or(self.body, |_| self.value());
        value.strip_prefix(['|', '>']).is_some_and(|rest| {
            rest.chars()
                .all(|c| matches!(c, '+' | '-') || c.is_ascii_digit())
        })
    }
}

/// What the keys of a mapping are.
#[derive(Debug, Clone, Copy)]
enum Scope {
    Macro,
    /// An action's, `None` until its `type` names one.
    Action(Option<ActionType>),
    Fields(&'static [FieldSpec]),
    /// Names, each with a mapping of these fields.
    Names(&'static [FieldSpec]),
    Unknown,
}

impl Scope {
    fn specs(self) -> impl Iterator<Item = &'static FieldSpec> {
        let (first, more): (&'static [FieldSpec], &'static [FieldSpec]) = match self {
            Self::Macro => (<Macro as Fields>::FIELDS, &[]),
            Self::Action(of) => (
                of.map_or(&[], ActionType::fields),
                <ActionFlags as Fields>::FIELDS,
            ),
            Self::Fields(fields) => (fields, &[]),
            Self::Names(_) | Self::Unknown => (&[], &[]),
        };
        first.iter().chain(more)
    }

    fn field(self, key: &str) -> Option<&'static FieldSpec> {
        self.specs().find_map(|spec| spec.written_as(key))
    }

    /// The key written here that is no field.
    fn own_key(self) -> Option<&'static str> {
        match self {
            Self::Macro => Some("name"),
            Self::Action(_) => Some("type"),
            Self::Fields(_) | Self::Names(_) | Self::Unknown => None,
        }
    }

    /// The mapping under `key`, or each in its list. `of` is the type that
    /// one names, when it is an action.
    fn under(self, key: &str, of: Option<ActionType>) -> Self {
        if let Self::Names(fields) = self {
            return Self::Fields(fields);
        }
        let Some(field) = self.field(key) else {
            return Self::Unknown;
        };
        match field.kind {
            FieldKind::Action | FieldKind::Actions => Self::Action(of),
            FieldKind::Keyed(_, fields) => Self::Names(fields),
            kind => kind.inner().map_or(Self::Unknown, Self::Fields),
        }
    }
}

struct Mapping<'a> {
    scope: Scope,
    /// The keys it has, but for the one on the line asked about.
    keys: Vec<&'a str>,
}

impl Mapping<'_> {
    /// The keys that may still be added.
    fn missing(&self) -> Vec<&'static str> {
        let has = |key: &&str| self.keys.contains(key);
        let own = self.scope.own_key().filter(|key| !has(key));
        let fields = self.scope.specs().filter_map(|field| {
            let mut keys = field.wire_keys();
            let one = matches!(field.kind, FieldKind::OneOf(_));
            if one && keys.iter().any(has) {
                return None;
            }
            keys.retain(|key| !has(key));
            Some(keys)
        });
        own.into_iter().chain(fields.flatten()).collect()
    }
}

/// The key whose list the item on line `at`, `indent` far in, is in, and
/// its line.
fn list_owner<'a>(lines: &[&'a str], at: usize, indent: usize) -> Option<(usize, Line<'a>)> {
    let above = lines[..at].iter().enumerate().rev();
    above
        .map(|(at, raw)| (at, Line::parse(raw)))
        .find(|(_, line)| !line.is_blank() && line.col <= indent)
        .filter(|(_, line)| line.opens_block())
}

/// The mapping whose keys stand at column `col` around line `at`.
fn mapping_at<'a>(lines: &[&'a str], at: usize, col: usize) -> Mapping<'a> {
    let asked = Line::parse(lines[at]);
    let mut members: Vec<Line<'a>> = Vec::new();
    let mut first = (at, asked);
    let mut parent = None;
    if !(asked.dash && asked.col == col) {
        for above in (0..at).rev() {
            let line = Line::parse(lines[above]);
            if line.is_blank() || line.col > col {
                continue;
            }
            if line.col < col {
                parent = Some((above, line));
                break;
            }
            members.push(line);
            first = (above, line);
            if line.dash {
                break;
            }
        }
    }
    let below = lines[at + 1..].iter().map(|raw| Line::parse(raw));
    members.extend(
        below
            .filter(|line| !line.is_blank() && line.col <= col)
            .take_while(|line| line.col == col && !line.dash),
    );
    let in_list = first.1.dash && first.1.col == col;
    let owner = if in_list {
        list_owner(lines, first.0, first.1.indent)
    } else {
        parent.filter(|(_, line)| line.opens_block())
    };
    let scope = match owner {
        None if col == 0 && parent.is_none() && !in_list => Scope::Macro,
        None => Scope::Unknown,
        Some((above, line)) => {
            let named = members.iter().find(|line| line.key() == Some("type"));
            let named = named.map(|line| line.value().trim_matches(['"', '\'']));
            let outer = mapping_at(lines, above, line.col).scope;
            let key = line.key().unwrap_or_default();
            outer.under(key, named.and_then(ActionType::from_key))
        }
    };
    Mapping {
        scope,
        keys: members.iter().filter_map(Line::key).collect(),
    }
}

/// What a value of `field` may be, when that can be listed.
fn wanted_value(field: &FieldSpec) -> Option<Wanted> {
    match field.kind {
        FieldKind::Enum(choices) => Some(Wanted::Words(choices.iter().map(|c| c.wire).collect())),
        FieldKind::Bool => Some(Wanted::Words(vec!["true", "false"])),
        FieldKind::Coord(kind) => Some(Wanted::Entity(EntityKind::Of(kind))),
        FieldKind::Ref(kind) => Some(Wanted::Entity(kind)),
        FieldKind::Output(_) => Some(Wanted::Variable),
        _ => None,
    }
}

/// The byte the line with byte `at` starts at, and its number from 0.
fn line_of(text: &str, at: usize) -> (usize, usize) {
    let start = text[..at].rfind('\n').map_or(0, |newline| newline + 1);
    (start, text[..start].matches('\n').count())
}

/// What is typed in `text` up to byte `cursor`, when something can be
/// offered for it.
pub(super) fn typed_at(text: &str, cursor: usize) -> Option<Typed> {
    let (start, at) = line_of(text, cursor);
    let raw = &text[start..cursor];
    let before = Line::parse(raw);
    if before.body.is_empty() || before.body.starts_with('#') {
        return None;
    }
    let lines: Vec<&str> = text.split('\n').collect();
    let typed = |from: usize, wanted| {
        let range = start + from..cursor;
        Some(Typed { range, wanted })
    };

    if let Some(key) = before.key() {
        // Only after a space, so that `key: value` comes out.
        let value = raw[before.col + key.len() + 1..].strip_prefix(' ')?;
        let from = raw.len() - value.trim_start().len();
        let scope = mapping_at(&lines, at, before.col).scope;
        if key == "type" && matches!(scope, Scope::Action(_)) {
            let types = ActionType::ALL.iter().map(|one| one.key()).collect();
            return typed(from, Wanted::Words(types));
        }
        return typed(from, wanted_value(scope.field(key)?)?);
    }
    if before.dash {
        let (above, owner) = list_owner(&lines, at, before.indent)?;
        let field = mapping_at(&lines, above, owner.col).scope;
        if let FieldKind::Refs(kind) = field.field(owner.key()?)?.kind {
            return typed(before.col, Wanted::Entity(kind));
        }
    }
    let missing = mapping_at(&lines, at, before.col).missing();
    typed(before.col, Wanted::Keys(missing))
}

/// Whether byte `at` is where a value or key starts: a `{` there opens a
/// mapping, not a variable.
pub(super) fn starts_value(text: &str, at: usize) -> bool {
    let (start, _) = line_of(text, at);
    let before = Line::parse(&text[start..at]);
    before.body.is_empty() || before.opens_block()
}

/// What Enter does at a text cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Enter {
    /// Put this there: a new line and its indent.
    Insert(String),
    /// Take the text from this byte on out, an item with nothing in it, and
    /// indent the line this far, out of the list.
    LeaveList { from: usize, indent: usize },
}

/// Enter at byte `cursor` of `text`: the new line stands where the next key
/// or item does.
pub(super) fn enter_at(text: &str, cursor: usize) -> Enter {
    let (start, at) = line_of(text, cursor);
    let before = Line::parse(&text[start..cursor]);
    let after = text[cursor..].split('\n').next().unwrap_or_default();
    let new_line = |indent: usize, item: &str| {
        let indent = " ".repeat(indent);
        Enter::Insert(format!("\n{indent}{item}"))
    };
    if !after.trim().is_empty() {
        return new_line(before.col, "");
    }
    let lines: Vec<&str> = text.split('\n').collect();
    if before.dash && before.body.is_empty() {
        let owner = list_owner(&lines, at, before.indent);
        return Enter::LeaveList {
            from: start,
            indent: owner.map_or(before.indent, |(_, line)| line.col),
        };
    }
    if before.opens_text() {
        return new_line(before.col + INDENT.len(), "");
    }
    if before.opens_block() {
        let scope = mapping_at(&lines, at, before.col).scope;
        let field = before.key().and_then(|key| scope.field(key));
        return if field.is_some_and(|field| field.kind.is_list()) {
            new_line(before.col, "- ")
        } else {
            new_line(before.col + INDENT.len(), "")
        };
    }
    if before.dash && before.key().is_none() {
        return new_line(before.indent, "- ");
    }
    new_line(before.col, "")
}

/// Move the lines that `range` touches one step in, or `out`. Returns where
/// the range is then.
pub(super) fn shift_lines(text: &mut String, range: Range<usize>, out: bool) -> Range<usize> {
    let (first, _) = line_of(text, range.start);
    let inside = text[range.clone()].match_indices('\n');
    let mut starts = vec![first];
    starts.extend(
        inside
            .map(|(at, _)| range.start + at + 1)
            .filter(|&at| at < range.end),
    );
    let Range { mut start, mut end } = range;
    for &at in starts.iter().rev() {
        if out {
            let spaces = text[at..].bytes().take(INDENT.len());
            let spaces = spaces.take_while(|byte| *byte == b' ').count();
            text.replace_range(at..at + spaces, "");
            start -= spaces.min(start.saturating_sub(at));
            end -= spaces.min(end - at);
        } else {
            text.insert_str(at, INDENT);
            if at <= start {
                start += INDENT.len();
            }
            end += INDENT.len();
        }
    }
    start..end
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::ProgramEntityKind;

    /// `text` with the cursor where `|` stands.
    fn wanted(text: &str) -> Option<Wanted> {
        let cursor = text.find('|').expect("a cursor");
        typed_at(&text.replacen('|', "", 1), cursor).map(|typed| typed.wanted)
    }

    fn keys(text: &str) -> Vec<&'static str> {
        match wanted(text) {
            Some(Wanted::Keys(keys)) => keys,
            other => panic!("expected keys, got {other:?}"),
        }
    }

    /// Every field that names something, and every choice, of every action
    /// type is completed in its action (`fields.md`).
    #[test]
    fn every_field_with_known_values_offers_them() {
        for &of in ActionType::ALL {
            for field in of.fields() {
                let head = format!(
                    "root:\n  type: loop\n  subactions:\n  - type: {}\n",
                    of.key()
                );
                let (text, want) = match field.kind {
                    FieldKind::Refs(kind) => (
                        format!("{head}    {}:\n    - Po|", field.key),
                        Wanted::Entity(kind),
                    ),
                    _ => match wanted_value(field) {
                        Some(want) => (format!("{head}    {}: |", field.key), want),
                        None => continue,
                    },
                };
                assert_eq!(wanted(&text), Some(want), "{text}");
            }
        }
    }

    #[test]
    fn keys_are_those_the_mapping_still_lacks() {
        let list = "name: a\nroot:\n  type: loop\n  subactions:\n";
        let search = keys(&format!(
            "{list}  - type: imagesearch\n    to|\n    targets: []\n"
        ));
        assert!(search.contains(&"tolerance") && search.contains(&"disabled"));
        assert!(!search.contains(&"targets") && !search.contains(&"type"));
        assert!(!search.contains(&"time"), "another action's");
        assert_eq!(keys(&format!("{list}  - t|\n")).first(), Some(&"type"));
        let press = keys(&format!("{list}  - type: press\n    key: a\n    b|"));
        assert!(!press.contains(&"button"), "a press has one or the other");
        let top = keys("name: a\n|x".replace("|x", "g|").as_str());
        assert!(top.contains(&"globaldelay") && !top.contains(&"name"));
    }

    #[test]
    fn a_variables_type_is_not_an_actions() {
        let variable = "variables:\n  score:\n    type: |";
        assert!(
            matches!(wanted(variable), Some(Wanted::Words(words)) if words.contains(&"number"))
        );
        assert_eq!(wanted("variables:\n  sc|"), Some(Wanted::Keys(vec![])));
        let action = "root:\n  type: |";
        assert!(matches!(wanted(action), Some(Wanted::Words(words)) if words.contains(&"wait")));
    }

    #[test]
    fn a_nested_list_offers_its_own_kind() {
        let text = "root:\n  type: loop\n  subactions:\n  - type: imagesearch\n    targets:\n    - Po|\n    searcharea: x\n";
        let item = EntityKind::Of(ProgramEntityKind::Item);
        assert_eq!(wanted(text), Some(Wanted::Entity(item)));
        let clause = "root:\n  type: loop\n  clauses:\n  - left: a\n    operator: |\n";
        assert!(matches!(wanted(clause), Some(Wanted::Words(words)) if words.contains(&"==")));
    }

    #[test]
    fn nothing_is_offered_where_nothing_is_known() {
        for text in [
            "root:\n  |",
            "# note|",
            "root:\n  type:|",
            "name: Fa|",
            "nonsense:\n  type: |",
            "- a|",
            "root:\n  type: loop\n  name: >-\n    type: |",
        ] {
            assert_eq!(wanted(text), None, "{text:?}");
        }
    }

    #[test]
    fn enter_stands_where_the_next_line_goes() {
        let insert = |text: &str| match enter_at(text, text.len()) {
            Enter::Insert(text) => text,
            Enter::LeaveList { .. } => panic!("{text:?} left the list"),
        };
        assert_eq!(insert("root:"), "\n  ");
        assert_eq!(insert("root:\n  type: loop\n  subactions:"), "\n  - ");
        assert_eq!(insert("  - type: wait"), "\n    ");
        assert_eq!(insert("    time: 5"), "\n    ");
        assert_eq!(insert("    targets:\n    - Shop~A"), "\n    - ");
        assert_eq!(insert("  text: |-"), "\n    ");
        let list = "  subactions:\n  - ";
        let (from, indent) = (list.len() - 4, 2);
        assert_eq!(
            enter_at(list, list.len()),
            Enter::LeaveList { from, indent }
        );
        assert_eq!(enter_at("a: b", 0), Enter::Insert("\n".into()));
    }

    #[test]
    fn the_lines_of_a_selection_move_in_and_out() {
        let mut text = String::from("a: 1\nb: 2\nc: 3");
        let moved = shift_lines(&mut text, 1..7, false);
        assert_eq!((text.as_str(), &moved), ("  a: 1\n  b: 2\nc: 3", &(3..11)));
        let back = shift_lines(&mut text, moved, true);
        assert_eq!((text.as_str(), back), ("a: 1\nb: 2\nc: 3", 1..7));
    }
}
