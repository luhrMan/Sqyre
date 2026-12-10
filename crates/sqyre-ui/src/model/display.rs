//! Display params and tree summary pills for actions.

use sqyre_domain::{
    field_spec, Action, ActionKind, ConditionBlock, ConditionClause, ConditionOperator, FieldRef,
    FieldSpec, Key, MatchMode, RepeatMode, ScalarValue, Show, WaitTilFoundConfig, EMPTY_NOT_SET,
};

/// One display parameter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DisplayParam {
    pub label: String,
    pub value: String,
    pub extra: bool,
}

impl DisplayParam {
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            extra: false,
        }
    }

    pub fn extra(label: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            extra: true,
        }
    }

    pub fn minimal(&self) -> &str {
        self.value.trim()
    }
}

/// Summary (inline) and extra (tooltip-only) params, excluding Type and empties.
pub(crate) fn split_display_params(
    params: &[DisplayParam],
) -> (Vec<&DisplayParam>, Vec<&DisplayParam>) {
    let mut summary = Vec::new();
    let mut extra = Vec::new();
    for p in params {
        if p.label.eq_ignore_ascii_case("Type") {
            continue;
        }
        if p.minimal().is_empty() {
            continue;
        }
        if p.extra {
            extra.push(p);
        } else {
            summary.push(p);
        }
    }
    (summary, extra)
}

/// One inline tree pill (value-only, or labeled output binding).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SummaryPill {
    pub text: String,
    pub prefix: Option<String>,
}

impl SummaryPill {
    pub(crate) fn display_text(&self) -> String {
        match &self.prefix {
            Some(p) => format!("{p}: {}", self.text),
            None => self.text.clone(),
        }
    }
}

/// Wait / repeat mode summary shown in the tree and tooltips.
pub(crate) trait WaitDisplay {
    fn display_wait_mode(&self, instant_label: &str) -> String;
}

impl WaitDisplay for WaitTilFoundConfig {
    fn display_wait_mode(&self, instant_label: &str) -> String {
        match self.repeat_mode {
            RepeatMode::WaitUntilFound => {
                if self.timeout().is_some() {
                    format!("{} seconds or until found", self.wait_til_found_seconds)
                } else {
                    format!("wait {}s", self.wait_til_found_seconds)
                }
            }
            RepeatMode::WaitWhileFound => {
                if self.timeout().is_some() {
                    format!("{} seconds or while found", self.wait_til_found_seconds)
                } else {
                    format!("wait while found ({}s)", self.wait_til_found_seconds)
                }
            }
            RepeatMode::RepeatUntilFound => {
                if self.timeout().is_some() {
                    format!("repeat until found ({}s)", self.wait_til_found_seconds)
                } else {
                    "repeat until found".to_string()
                }
            }
            RepeatMode::RepeatWhileFound => {
                if self.timeout().is_some() {
                    format!("repeat while found ({}s)", self.wait_til_found_seconds)
                } else {
                    "repeat while found".to_string()
                }
            }
            RepeatMode::Once => instant_label.to_string(),
        }
    }
}

/// One-line condition clause summary (e.g. `{a} == 1`).
pub(crate) trait ConditionDisplay {
    fn summary(&self) -> String;
}

impl ConditionDisplay for ConditionClause {
    fn summary(&self) -> String {
        let left = self.left.as_display();
        let right = self.right.as_display();
        match self.operator {
            ConditionOperator::IsSet | ConditionOperator::IsEmpty => {
                format!("{left} {}", self.operator)
            }
            _ => format!("{left} {} {right}", self.operator),
        }
    }
}

fn condition_summary(match_mode: MatchMode, clauses: &[ConditionClause]) -> String {
    let sep = match match_mode {
        MatchMode::Any => " | ",
        MatchMode::All => " & ",
    };
    clauses
        .iter()
        .map(ConditionClause::summary)
        .collect::<Vec<_>>()
        .join(sep)
}

fn format_float(f: f64) -> String {
    let s = format!("{f:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// Params for tree/tooltip display, plus derived tree pills.
pub(crate) trait ActionDisplay {
    /// Params for tree/tooltip display.
    fn display_params(&self) -> Vec<DisplayParam>;

    /// Tree-row params: Image Search omits Items (shown as thumbs/count instead).
    fn display_params_for_tree(&self) -> Vec<DisplayParam>;

    /// Inline summary pill texts (primary params only; no output bindings).
    fn tree_summary_pills(&self) -> Vec<SummaryPill>;
}

impl ActionDisplay for Action {
    fn display_params(&self) -> Vec<DisplayParam> {
        kind_display_params(&self.kind)
    }

    fn display_params_for_tree(&self) -> Vec<DisplayParam> {
        let params = self.display_params();
        if self.action_type() != sqyre_domain::ActionType::ImageSearch {
            return params;
        }
        params
            .into_iter()
            .filter(|p| {
                !p.label.eq_ignore_ascii_case("Items") && !p.label.eq_ignore_ascii_case("Tags")
            })
            .collect()
    }

    fn tree_summary_pills(&self) -> Vec<SummaryPill> {
        let params = self.display_params_for_tree();
        let (summary, _) = split_display_params(&params);
        // Prefix when a summary value is also the action's set-variable name;
        // do not append produced outputs (X/Y, OCR text, nav refs, etc.).
        let binding_labels: std::collections::HashMap<String, String> = self
            .variable_bindings()
            .into_iter()
            .filter(|b| matches!(b.role, sqyre_domain::BindingRole::Value))
            .map(|b| {
                let label = b.role.pill_label().to_string();
                (b.name, label)
            })
            .collect();

        summary
            .into_iter()
            .map(|p| {
                let text = p.minimal().to_string();
                let prefix = binding_labels.get(&text).cloned();
                SummaryPill { text, prefix }
            })
            .collect()
    }
}

/// Params for one action kind: its type, then each field its table shows
/// (tree fields inline, tip fields in the tip), in table order, formatted by
/// kind. Only the composite summaries (detection wait, condition clauses)
/// are per kind.
fn kind_display_params(kind: &ActionKind) -> Vec<DisplayParam> {
    // User-visible Type always uses taxonomy labels; wire keys stay serde-only.
    let mut params = vec![DisplayParam::new("Type", kind.action_type().label())];
    kind.visit(|spec, value| {
        if spec.show == Show::Never || kind.ignores(spec.key) {
            return;
        }
        if let Some(param) = composite(kind, spec) {
            params.push(param);
            return;
        }
        field_params(spec, value, &mut params);
    });
    params
}

/// The composite summary standing in for `spec`, which anchors it.
fn composite(kind: &ActionKind, spec: &'static FieldSpec) -> Option<DisplayParam> {
    if spec == field_spec!(in WaitTilFoundConfig, "repeatmode") {
        let wait = kind.detection()?.wait.display_wait_mode("instant");
        return Some(DisplayParam::extra(spec.label, wait));
    }
    if spec == field_spec!(in ConditionBlock, "clauses") {
        let condition = match kind {
            ActionKind::While { condition, .. } | ActionKind::Conditional { condition, .. } => {
                condition
            }
            _ => return None,
        };
        let summary = condition_summary(condition.match_mode, &condition.clauses);
        return Some(DisplayParam::extra(spec.label, summary));
    }
    None
}

/// Params for one shown field: rows show their shown fields (or their
/// count when none show); any other field shows one value.
fn field_params(spec: &'static FieldSpec, value: FieldRef<'_>, params: &mut Vec<DisplayParam>) {
    if let FieldRef::Rows(rows) = value {
        let shown = spec.rows().iter().any(|f| f.show != Show::Never);
        if !shown {
            params.push(shown_param(spec, rows.len().to_string(), false));
            return;
        }
        for i in 0..rows.len() {
            rows.row(i).visit(&mut |row_spec, row_value| {
                if row_spec.show != Show::Never {
                    field_params(row_spec, row_value, params);
                }
            });
        }
        if rows.is_empty() && spec.needed {
            params.push(shown_param(spec, EMPTY_NOT_SET.into(), false));
        }
        return;
    }
    let text = with_unit(spec, value, field_text(spec, value));
    let text = if text.trim().is_empty() && spec.needed {
        EMPTY_NOT_SET.to_string()
    } else {
        text
    };
    // An unset point, search area or cell range shows inline.
    let unset_coord = matches!(value, FieldRef::Coord(c) if c.is_empty());
    params.push(shown_param(spec, text, unset_coord));
}

/// A number with its spec's unit: `250 ms`, `12%`. Text (a variable or an
/// expression) and empty values stay as they are.
fn with_unit(spec: &FieldSpec, value: FieldRef<'_>, text: String) -> String {
    let Some(unit) = spec.unit else {
        return text;
    };
    let number = match value {
        FieldRef::Int(_) | FieldRef::Float(_) => true,
        FieldRef::Scalar(v) => matches!(v, ScalarValue::Int(_) | ScalarValue::Float(_)),
        _ => false,
    };
    match (number, unit) {
        (false, _) => text,
        (true, "%") => format!("{text}%"),
        (true, unit) => format!("{text} {unit}"),
    }
}

fn shown_param(spec: &FieldSpec, value: String, inline: bool) -> DisplayParam {
    if spec.show == Show::Tree || inline {
        DisplayParam::new(spec.label, value)
    } else {
        DisplayParam::extra(spec.label, value)
    }
}

/// One field's value as text; empty when unset (or false).
fn field_text(spec: &FieldSpec, value: FieldRef<'_>) -> String {
    match value {
        FieldRef::Text(t) => t.to_string(),
        FieldRef::Bool(b) => if b { spec.label } else { "" }.to_string(),
        FieldRef::Int(i) => i.to_string(),
        FieldRef::Float(f) => format_float(f),
        FieldRef::Scalar(v) => v.as_display(),
        FieldRef::Coord(c) => c.display_label().to_string(),
        FieldRef::Strings(list) => {
            if list.is_empty() {
                String::new()
            } else {
                list.len().to_string()
            }
        }
        FieldRef::Enum(e) => e.label().to_string(),
        FieldRef::Key(key) => key.map_or("", Key::as_str).to_string(),
        FieldRef::Keys(keys) => sqyre_domain::join_keys(keys, "+"),
        FieldRef::Rows(rows) => rows.len().to_string(),
        FieldRef::Actions(actions) => actions.len().to_string(),
    }
}
