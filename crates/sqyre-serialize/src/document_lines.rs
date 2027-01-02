//! A macro document being edited: read and checked as a whole, a refusal
//! naming the line that causes it. Lines are counted from 0.

use std::collections::HashMap;

use libyaml_safer::{ErrorKind, Event, EventData, Parser};
use serde_yaml::Value;
use sqyre_domain::{kind, EntityName, Macro, VariableDecl, ELSE_ACTIONS, SUBACTIONS};
use sqyre_validate::{ActionFindings, FieldStep, ValidateError};
use thiserror::Error;

use crate::macro_codec::{decode_macro_from_map, parse_guarded, split_document, NAME};
use crate::{report_macro_entry_schema, MacroYamlError, SerializeError};

/// Why a macro document was refused, and where.
#[derive(Debug, Error)]
#[error("{error}")]
pub struct RefusedDocument {
    /// The line that causes it; none when no one line does.
    pub line: Option<usize>,
    #[source]
    pub error: MacroYamlError,
}

/// The macro in `yaml`, with its name, checked to be one that can run. The
/// name is the library's to check and to make free.
pub fn read_macro_document(
    yaml: &str,
) -> Result<(EntityName<kind::Macro>, Macro), RefusedDocument> {
    let at = |path: &str, error: MacroYamlError| RefusedDocument {
        line: Some(Lines::of(yaml).at(path)),
        error,
    };
    if yaml.trim().is_empty() {
        return Err(at("", MacroYamlError::Empty));
    }
    let doc = parse_guarded(yaml).map_err(|error| RefusedDocument {
        line: unread_line(yaml, &error),
        error: error.into(),
    })?;
    if is_whole_database(&doc) {
        return Err(at("/macros", MacroYamlError::WholeDatabase));
    }
    let (name, entry) =
        split_document(doc).map_err(|error| at(&format!("/{NAME}"), error.into()))?;
    let report = report_macro_entry_schema(&entry);
    if let Some(first) = report.errors.first() {
        return Err(at(&first.path.clone(), MacroYamlError::Schema(report)));
    }
    let macro_ = decode_macro_from_map(&entry).map_err(|error| RefusedDocument {
        // What the field tables let pass is a root that is no loop.
        line: Some(Lines::of(yaml).at(&format!("{}/type", root_path()))),
        error: error.into(),
    })?;
    sqyre_validate::validate_macro(&macro_)
        .map_err(|error| at(&invalid_path(&macro_, &error), error.into()))?;
    Ok((name, macro_))
}

fn is_whole_database(doc: &Value) -> bool {
    doc.get("macros").is_some() && doc.get(Macro::ROOT.spec().key).is_none()
}

/// The path of a macro's root in its document.
fn root_path() -> String {
    format!("/{}", Macro::ROOT.spec().key)
}

/// The line of the macro's name in the document `yaml`.
pub fn macro_name_line(yaml: &str) -> usize {
    Lines::of(yaml).at(&format!("/{NAME}"))
}

/// The line that keeps `yaml` from being read as YAML.
fn unread_line(yaml: &str, error: &SerializeError) -> Option<usize> {
    match error {
        SerializeError::Alias { line } => Some(*line),
        SerializeError::Parse(error) => {
            let problem = error.problem_mark()?.line as usize;
            let context = error.context_mark().map(|mark| mark.line as usize);
            // What a word or quote lacks is missed only after it, and what
            // is never closed only at the end.
            let written =
                |line: usize| yaml.lines().nth(line).is_some_and(|l| !l.trim().is_empty());
            let missed_later = error.kind() == ErrorKind::Scanner || !written(problem);
            Some(context.filter(|_| missed_later).unwrap_or(problem))
        }
        SerializeError::Yaml(_) => Lines::of(yaml).repeated,
        SerializeError::Message(_)
        | SerializeError::TooDeep
        | SerializeError::TooLarge { .. }
        | SerializeError::RootNotALoop
        | SerializeError::NoName
        | SerializeError::NotAMapping { .. } => None,
    }
}

/// The path in a document of what `error` refuses in `macro_`, whose numbers
/// the field tables have let pass.
fn invalid_path(macro_: &Macro, error: &ValidateError) -> String {
    if let ValidateError::NumberVariableStart { name } = error {
        let variables = Macro::VARIABLE_DECLS.spec().key;
        let start = VariableDecl::INITIAL_VALUE.spec().key;
        return format!("/{variables}/{}/{start}", name.as_str());
    }
    let mut path = root_path();
    let findings = ActionFindings::of(macro_);
    let Some((id, error)) = findings.errors.first() else {
        return path;
    };
    // The root is not below itself, and has no steps.
    for (in_else, n) in macro_.root.find_child_path(*id).unwrap_or_default() {
        let list = if in_else { ELSE_ACTIONS } else { SUBACTIONS };
        path.push_str(&format!("/{list}/{n}"));
    }
    for step in error.field_steps() {
        match step {
            FieldStep::Field(key) => path.push_str(&format!("/{key}")),
            FieldStep::Row(n) => path.push_str(&format!("/{n}")),
        }
    }
    path
}

/// The line of each key and list entry of a document, by its path as the
/// field tables' check writes it (`/root/subactions/0/type`).
#[derive(Default)]
struct Lines {
    by_path: HashMap<String, usize>,
    /// The first key written a second time in one mapping.
    repeated: Option<usize>,
}

impl Lines {
    /// Those of `yaml`, which is known safe to walk, up to what cannot be
    /// read.
    fn of(yaml: &str) -> Self {
        let mut lines = Self::default();
        let mut parser = Parser::new();
        parser.set_input(yaml.as_bytes());
        while let Ok(event) = parser.parse() {
            match event.data {
                EventData::StreamEnd => break,
                EventData::MappingStart { .. } | EventData::SequenceStart { .. } => {
                    lines.by_path.insert(String::new(), line_of(&event));
                    if lines.walk(&mut parser, &event, "").is_none() {
                        break;
                    }
                }
                _ => {}
            }
        }
        lines
    }

    /// Note what `node`, which is at `path`, holds. None at the end of what
    /// can be read.
    fn walk(&mut self, parser: &mut Parser<&[u8]>, node: &Event, path: &str) -> Option<()> {
        match node.data {
            EventData::MappingStart { .. } => loop {
                let key = parser.parse().ok()?;
                let at = match &key.data {
                    EventData::MappingEnd => return Some(()),
                    EventData::Scalar { value, .. } => format!("{path}/{value}"),
                    // A key that is no text has no path of its own.
                    _ => {
                        self.walk(parser, &key, path)?;
                        path.to_string()
                    }
                };
                let line = line_of(&key);
                if matches!(key.data, EventData::Scalar { .. })
                    && self.by_path.insert(at.clone(), line).is_some()
                {
                    self.repeated.get_or_insert(line);
                }
                let value = parser.parse().ok()?;
                self.walk(parser, &value, &at)?;
            },
            EventData::SequenceStart { .. } => {
                for n in 0.. {
                    let item = parser.parse().ok()?;
                    if matches!(item.data, EventData::SequenceEnd) {
                        break;
                    }
                    let at = format!("{path}/{n}");
                    self.by_path.insert(at.clone(), line_of(&item));
                    self.walk(parser, &item, &at)?;
                }
                Some(())
            }
            _ => Some(()),
        }
    }

    /// The line of `path`, or of the nearest thing around it that is
    /// written.
    fn at(&self, path: &str) -> usize {
        let mut path = path.trim_end_matches('/');
        loop {
            if let Some(line) = self.by_path.get(path) {
                return *line;
            }
            match path.rsplit_once('/') {
                Some((around, _)) => path = around,
                None => return 0,
            }
        }
    }
}

fn line_of(event: &Event) -> usize {
    event.start_mark.line as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The line, as written, that `yaml` is refused for.
    fn refused(yaml: &str) -> &str {
        let refused = read_macro_document(yaml).unwrap_err();
        let line = refused.line.unwrap_or_else(|| panic!("no line: {refused}"));
        yaml.lines().nth(line).expect("a line of the text").trim()
    }

    const HEAD: &str = "name: Farm\nroot:\n  type: loop\n  name: root\n  subactions:\n";

    #[test]
    fn a_good_document_is_read() {
        let yaml = format!("{HEAD}  - type: wait\n    time: 5\n");
        let (name, macro_) = read_macro_document(&yaml).expect("a macro");
        assert_eq!((name.as_str(), macro_.root.children().len()), ("Farm", 1));
    }

    /// Text that is no YAML is refused at the line that breaks it
    /// (`fields.md`).
    #[test]
    fn text_that_cannot_be_read_names_its_line() {
        for (yaml, line) in [
            ("name: a\nroot: [broken\n", "root: [broken"),
            (
                "name: a\ntags: \"open\nroot:\n  type: loop\n",
                "tags: \"open",
            ),
            ("name: a\nroot:\n  type: loop\n word\n  name: b\n", "word"),
            ("name: a\nroot:\n  type: loop\n   name: b\n", "name: b"),
            ("name: &a b\ntags:\n- *a\n", "- *a"),
            ("name: a\nroot:\n  type: loop\n  type: wait\n", "type: wait"),
        ] {
            assert_eq!(refused(yaml), line, "{yaml}");
        }
    }

    /// A document that is no good macro is refused at the key or action that
    /// is wrong (`fields.md`).
    #[test]
    fn a_macro_that_cannot_run_names_its_line() {
        for (after, line) in [
            ("  - type: wiat\n", "- type: wiat"),
            ("  - type: wait\n  - name: x\n    text: y\n", "- name: x"),
            (
                "  - type: wait\n  - type: loop\n    subactions:\n    - type: wait\n      waitmode: no\n",
                "waitmode: no",
            ),
            ("  - type: wait\n    waitmode: continuekey\n", "- type: wait"),
            ("  - type: wait\nglobaldelay: 5000\n", "globaldelay: 5000"),
            ("  - type: wait\n    tiem: 5\n", "tiem: 5"),
            ("  - type: wait\ntgas: [x]\n", "tgas: [x]"),
            (
                "  - type: wait\nvariables:\n  n:\n    type: number\n    initialvalue: x\n",
                "initialvalue: x",
            ),
        ] {
            assert_eq!(refused(&format!("{HEAD}{after}")), line, "{after}");
        }
        assert_eq!(refused("# none\nroot:\n  type: loop\n"), "root:");
        assert_eq!(refused("name: a\nroot:\n  type: wait\n"), "type: wait");
    }

    /// Words alone hold no line to point at but the first.
    #[test]
    fn text_that_is_no_mapping_is_refused_at_its_start() {
        assert_eq!(refused("words\n"), "words");
        assert_eq!(refused("# all\nmacros:\n  a: {}\n"), "macros:");
        assert_eq!(read_macro_document("").unwrap_err().line, Some(0));
    }
}
