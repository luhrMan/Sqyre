//! The action tree's rows and what each says: its icon, pills and tip.

#[cfg(test)]
mod tests;

use sqyre_domain::{
    Action, ActionKind, ColorSource, Condition, Count, EntityKind, FieldRef, FieldSpec,
    LoopJumpMode, MatchMode, NameKey, PressInput, PressState, RepeatMode, ScalarValue, Show,
    TreeNodeRef, Visit, WaitTilFoundConfig, EMPTY_NOT_SET,
};
use sqyre_ui::{ActionIconSpec, PlaceRef, RowTip, TipSection, TreeNode, TreeRow};

/// Flatten a macro's action tree into walk rows (pre-order), with
/// Else folders where visible and disabled inherited for display.
pub fn build_tree_rows(root: &Action) -> Vec<TreeRow> {
    let mut rows = Vec::new();
    push_action(&mut rows, root, 0, TreeNodeRef::Action(root.id), false);
    rows
}

fn push_action(
    rows: &mut Vec<TreeRow>,
    action: &Action,
    depth: usize,
    containing_list: TreeNodeRef,
    ancestor_disabled: bool,
) {
    let disabled = action.flags.disabled || ancestor_disabled;
    let (pills, tip, places) = summary_params(action);
    rows.push(TreeRow {
        node: TreeNode::Action(action.id),
        label: action.display_name(),
        count: None,
        icon: icon_for(action),
        category: Some(action.action_type().category()),
        containing_list,
        depth,
        disabled,
        is_dir: action.is_branch() || action.else_folder_visible(),
        problem: None,
        closed_problem: None,
        has_else: action.has_else(),
        else_visible: action.else_folder_visible(),
        pills,
        tip: Some(tip),
        places,
        targets_tip: Vec::new().into(),
        program_icon: None,
    });
    if action.is_branch() {
        for child in action.children() {
            push_action(
                rows,
                child,
                depth + 1,
                TreeNodeRef::Action(action.id),
                disabled,
            );
        }
    }
    if action.else_folder_visible() {
        let kids = action.else_children().unwrap_or(&[]);
        rows.push(TreeRow {
            node: TreeNode::Else(action.id),
            label: "Else".to_string(),
            count: Some(kids.len()),
            icon: ActionIconSpec::Glyph(""),
            category: None,
            containing_list: TreeNodeRef::Action(action.id),
            // Level with its action (`action-tree.md`).
            depth,
            disabled,
            is_dir: true,
            problem: None,
            closed_problem: None,
            has_else: false,
            else_visible: false,
            pills: Vec::new(),
            tip: None,
            places: Vec::new(),
            targets_tip: Vec::new().into(),
            program_icon: None,
        });
        for child in kids {
            push_action(
                rows,
                child,
                depth + 1,
                TreeNodeRef::ElseFolder {
                    parent_id: action.id,
                },
                disabled,
            );
        }
    }
}

/// The first program `action` references in form order, by name
/// key: a program reference, a point or search-area reference,
/// or an item target. A Focus Window names a process, not a
/// program — the app matches its binding to a program itself.
pub(crate) fn first_referenced_program(action: &Action) -> Option<NameKey> {
    fn walk(value: FieldRef<'_>, found: &mut Option<NameKey>) {
        if found.is_some() {
            return;
        }
        match value {
            FieldRef::Ref(name, EntityKind::Program) => {
                let key = NameKey::of(name);
                if !key.is_empty() {
                    *found = Some(key);
                }
            }
            FieldRef::Point(point) => {
                *found = point.program().map(|program| program.key().clone());
            }
            FieldRef::Area(area) => {
                *found = area.program().map(|program| program.key().clone());
            }
            FieldRef::Path(path) => {
                *found = path.program().map(|program| program.key().clone());
            }
            FieldRef::ItemRefs(targets) => {
                for target in targets {
                    if let Some(program) = target.program() {
                        *found = Some(program.key().clone());
                        break;
                    }
                }
            }
            FieldRef::Rows(rows) => {
                for index in 0..rows.len() {
                    rows.row(index).visit(&mut |_, value| walk(value, found));
                    if found.is_some() {
                        break;
                    }
                }
            }
            FieldRef::Keyed(rows) => {
                for index in 0..rows.len() {
                    rows.row(index).visit(&mut |_, value| walk(value, found));
                    if found.is_some() {
                        break;
                    }
                }
            }
            FieldRef::Nested(inner) => {
                inner.visit(&mut |_, value| walk(value, found));
            }
            FieldRef::Toggle(Some(inner)) => {
                inner.visit(&mut |_, value| walk(value, found));
            }
            _ => {}
        }
    }
    let mut found = None;
    action.kind.visit(&mut |_, value| walk(value, &mut found));
    found
}

/// One shown field for a tree row's pills and tooltip
/// (`fields.md` pills and tips): its form label, its value as
/// shown outside the editor, and whether it also earns a pill.
struct SummaryParam {
    label: &'static str,
    value: String,
    inline: bool,
    /// The point or search area the value names.
    place: Option<PlaceRef>,
}

/// The points and search areas that the shown fields of `action` name.
#[cfg(any(target_os = "linux", target_os = "windows"))]
pub(crate) fn named_places(action: &Action) -> Vec<PlaceRef> {
    summary_params(action).2
}

/// The pills and tooltip one action row carries, derived at
/// commit from its fields in form order (I15: the walk reads them,
/// never computes them). Pills are the tree-shown fields' values
/// (a set variable's pill is prefixed by its binding's label);
/// the tooltip lists every shown field as `Label: value`, under the
/// titles of the form's sections. An
/// empty field the thing needs shows "Not set"; other empty
/// fields are left out. The points and search areas they name go
/// with them, for the tooltip to picture. Two summaries stand for several fields:
/// a detection's wait is one Wait mode line, and a condition's
/// clauses are one line joined by "&" or "|" (`action-tree.md`).
fn summary_params(action: &Action) -> (Vec<String>, RowTip, Vec<PlaceRef>) {
    let mut params: Vec<SummaryParam> = Vec::new();
    // The section each of them is in.
    let mut sections: Vec<&'static str> = Vec::new();
    action.kind.visit(&mut |spec, value| {
        if spec.show == Show::Never || action.kind.ignores(spec) {
            return;
        }
        if let Some(param) = composite_summary(action, spec) {
            params.push(param);
        } else {
            field_summary_params(spec, value, &mut params);
        }
        sections.resize(params.len(), spec.section);
    });
    let bindings: std::collections::HashMap<String, &'static str> = action
        .variable_bindings()
        .into_iter()
        .filter(|binding| binding.role == sqyre_domain::BindingRole::Value)
        .map(|binding| {
            (
                format!("{{{}}}", binding.name.as_str()),
                binding.pill_label(),
            )
        })
        .collect();
    let pills = params
        .iter()
        .filter(|param| param.inline)
        .map(|param| match bindings.get(param.value.as_str()) {
            Some(prefix) => format!("{prefix}: {}", param.value),
            None => param.value.clone(),
        })
        .collect();
    let places = params
        .iter_mut()
        .filter_map(|param| param.place.take())
        .collect();
    let mut tip = RowTip {
        // The row shows its pills in place of its name, so the tip names
        // the action's type (`action-tree.md`).
        title: action.action_type().label().to_string(),
        sections: Vec::new(),
    };
    for (title, param) in sections.into_iter().zip(params) {
        let line = (param.label.to_string(), param.value);
        match tip
            .sections
            .iter_mut()
            .find(|section| section.title == title)
        {
            Some(section) => section.lines.push(line),
            None => tip.sections.push(TipSection {
                title,
                lines: vec![line],
            }),
        }
    }
    (pills, tip, places)
}

/// The composite summary standing in for `spec`, which anchors it:
/// a detection's wait mode line, or a condition's clauses join.
fn composite_summary(action: &Action, spec: &'static FieldSpec) -> Option<SummaryParam> {
    if spec.key == "repeatmode" {
        let detection = action.kind.detection()?;
        return Some(SummaryParam {
            label: spec.label,
            value: wait_mode_line(&detection.wait),
            inline: false,
            place: None,
        });
    }
    if spec.key == "clauses" {
        let condition: &Condition = match &action.kind {
            ActionKind::Conditional(conditional) => &conditional.condition,
            ActionKind::Loop(loop_) => loop_.condition.as_ref()?,
            _ => return None,
        };
        return Some(SummaryParam {
            label: spec.label,
            value: set_text(spec, condition_line(condition))?,
            inline: false,
            place: None,
        });
    }
    None
}

/// A detection's wait as one line (`action-tree.md`): its mode,
/// with its seconds when it has a limit.
fn wait_mode_line(wait: &WaitTilFoundConfig) -> String {
    let seconds = wait.wait_til_found_seconds.0.map(format_float);
    match (wait.repeat_mode, seconds) {
        (RepeatMode::Once, _) => "instant".to_string(),
        (RepeatMode::WaitUntilFound, Some(seconds)) => {
            format!("{seconds} seconds or until found")
        }
        (RepeatMode::WaitUntilFound, None) => "wait until found".to_string(),
        (RepeatMode::WaitWhileFound, Some(seconds)) => {
            format!("{seconds} seconds or while found")
        }
        (RepeatMode::WaitWhileFound, None) => "wait while found".to_string(),
        (RepeatMode::RepeatUntilFound, Some(seconds)) => {
            format!("repeat until found ({seconds}s)")
        }
        (RepeatMode::RepeatUntilFound, None) => "repeat until found".to_string(),
        (RepeatMode::RepeatWhileFound, Some(seconds)) => {
            format!("repeat while found ({seconds}s)")
        }
        (RepeatMode::RepeatWhileFound, None) => "repeat while found".to_string(),
    }
}

/// A condition's clauses as one line, joined by "&" (all) or "|"
/// (any) (`action-tree.md`).
fn condition_line(condition: &Condition) -> String {
    let separator = match condition.match_mode {
        MatchMode::Any => " | ",
        MatchMode::All => " & ",
    };
    condition
        .clauses
        .iter()
        .map(|clause| {
            if clause.operator.is_unary() {
                format!("{} {}", clause.left.as_display(), clause.operator)
            } else {
                format!(
                    "{} {} {}",
                    clause.left.as_display(),
                    clause.operator,
                    clause.right.as_display()
                )
            }
        })
        .collect::<Vec<_>>()
        .join(separator)
}

/// Params for one shown field: a field of rows or a group shows its
/// shown fields; any other field shows one value.
fn field_summary_params(
    spec: &'static FieldSpec,
    value: FieldRef<'_>,
    params: &mut Vec<SummaryParam>,
) {
    match value {
        FieldRef::Output(..) => {}
        FieldRef::Rows(rows) => {
            let rows: Vec<_> = (0..rows.len()).map(|i| rows.row(i)).collect();
            rows_summary_params(spec, &rows, params);
        }
        FieldRef::Keyed(rows) => {
            let rows: Vec<_> = (0..rows.len()).map(|i| rows.row(i)).collect();
            rows_summary_params(spec, &rows, params);
        }
        FieldRef::Nested(inner) | FieldRef::Toggle(Some(inner)) => {
            inner.visit(&mut |inner_spec, inner_value| {
                if inner_spec.show != Show::Never && !inner.ignores(inner_spec) {
                    field_summary_params(inner_spec, inner_value, params);
                }
            });
        }
        other => {
            let text = with_unit(spec, other, field_summary_text(spec, other));
            let Some(text) = set_text(spec, text) else {
                return;
            };
            // A point, search area or cell range that is needed and unset
            // shows its pill inline even when a set one is tooltip-only.
            let unset_coord = spec.needed
                && matches!(
                    other,
                    FieldRef::Point(sqyre_domain::CoordRef::Unset)
                        | FieldRef::Area(sqyre_domain::CoordRef::Unset)
                );
            push_summary_param(spec, text, unset_coord, params);
            let place = match other {
                FieldRef::Point(point) => Some(PlaceRef::Point(point.clone())),
                FieldRef::Area(area) => Some(PlaceRef::Area(area.clone())),
                FieldRef::Path(path) => Some(PlaceRef::Path(path.clone())),
                _ => None,
            };
            if let Some(param) = params.last_mut() {
                param.place = place;
            }
        }
    }
}

/// `text` as a field's summary: an empty one reads "Not set" where the
/// thing needs the field, and is left out where it does not (`fields.md`).
fn set_text(spec: &FieldSpec, text: String) -> Option<String> {
    if !text.trim().is_empty() {
        return Some(text);
    }
    spec.needed.then(|| EMPTY_NOT_SET.to_string())
}

/// Params for a field of `rows`: what their fields show, or how many
/// there are when those show nothing.
fn rows_summary_params(
    spec: &'static FieldSpec,
    rows: &[&dyn Visit],
    params: &mut Vec<SummaryParam>,
) {
    if !any_row_shown(rows) {
        let count = if rows.is_empty() {
            String::new()
        } else {
            rows.len().to_string()
        };
        if let Some(text) = set_text(spec, count) {
            push_summary_param(spec, text, false, params);
        }
        return;
    }
    for row in rows {
        row.visit(&mut |row_spec, row_value| {
            if row_spec.show != Show::Never {
                field_summary_params(row_spec, row_value, params);
            }
        });
    }
}

fn any_row_shown(rows: &[&dyn Visit]) -> bool {
    rows.iter().any(|row| {
        let mut shown = false;
        row.visit(&mut |spec, _| {
            if spec.show != Show::Never {
                shown = true;
            }
        });
        shown
    })
}

fn push_summary_param(
    spec: &'static FieldSpec,
    value: String,
    inline: bool,
    params: &mut Vec<SummaryParam>,
) {
    params.push(SummaryParam {
        label: spec.label,
        value,
        inline: inline || spec.show == Show::Tree,
        place: None,
    });
}

/// A number with its spec's unit: `250 ms`, `12%`. Text (a variable
/// or an expression) and empty values stay as they are.
fn with_unit(spec: &FieldSpec, value: FieldRef<'_>, text: String) -> String {
    if text.trim().is_empty() {
        return text;
    }
    let number = matches!(
        value,
        FieldRef::Number(_)
            | FieldRef::Bounded(..)
            | FieldRef::Positive(_)
            | FieldRef::OptionalPositive(_)
    ) || matches!(
        value,
        FieldRef::NumberExpr(ScalarValue::Int(_) | ScalarValue::Float(_))
            | FieldRef::Value(ScalarValue::Int(_) | ScalarValue::Float(_))
    );
    match (number, spec.unit) {
        (true, Some("%")) => format!("{text}%"),
        (true, Some(unit)) => format!("{text} {unit}"),
        _ => text,
    }
}

fn format_float(value: f64) -> String {
    let text = format!("{value:.2}");
    text.trim_end_matches('0').trim_end_matches('.').to_string()
}

/// One field's value as shown outside its editor; empty when
/// unset (or a false bool).
fn field_summary_text(spec: &FieldSpec, value: FieldRef<'_>) -> String {
    match value {
        FieldRef::Text(text)
        | FieldRef::Name(text)
        | FieldRef::Ref(text, _)
        | FieldRef::HexColor(text) => text.to_string(),
        // Named as a reference, which shows as a chip (`fields.md`).
        FieldRef::Output(text, _) if !text.trim().is_empty() => format!("{{{text}}}"),
        FieldRef::Output(..) => String::new(),
        FieldRef::Bool(true) | FieldRef::OptionalBool(Some(true)) => spec.label.to_string(),
        FieldRef::Bool(false)
        | FieldRef::OptionalBool(Some(false))
        | FieldRef::OptionalBool(None) => String::new(),
        FieldRef::Number(number) => number.get().map_or_else(String::new, format_float),
        FieldRef::Bounded(number, _) => number.get().map_or_else(String::new, format_float),
        FieldRef::Positive(number) => number.to_string(),
        FieldRef::Monitor(monitor) => monitor.get().to_string(),
        FieldRef::OptionalPositive(number) => {
            number.map_or_else(String::new, |number| number.to_string())
        }
        FieldRef::Value(scalar) | FieldRef::NumberExpr(scalar) => scalar.as_display(),
        FieldRef::Point(coord) => coord.display_label(),
        FieldRef::Area(coord) => coord.display_label(),
        FieldRef::Path(coord) => coord.display_label(),
        FieldRef::Color(ColorSource::Unset) => String::new(),
        FieldRef::Color(ColorSource::Rgb(rgb)) => rgb.to_string(),
        FieldRef::Color(ColorSource::Var(name)) => format!("{{{}}}", name.as_str()),
        FieldRef::Color(ColorSource::Malformed(text)) => text.clone(),
        FieldRef::Count(None) => String::new(),
        FieldRef::Count(Some(Count::Times(times))) => times.to_string(),
        FieldRef::Count(Some(Count::Expr(text))) => text.clone(),
        FieldRef::Count(Some(Count::Malformed(text))) => text.clone(),
        FieldRef::ItemRefs(items) => count_text(items.len()),
        FieldRef::Tags(tags) => count_text(tags.len()),
        FieldRef::TagFilters(filters) => count_text(filters.len()),
        FieldRef::Enum(choices) => choices.label().to_string(),
        FieldRef::Key(key) => key.as_str().to_string(),
        FieldRef::OptionalKey(Some(key)) => key.as_str().to_string(),
        FieldRef::OptionalKey(None) => String::new(),
        FieldRef::Keys(keys) => sqyre_domain::join_keys(keys, "+"),
        FieldRef::FixedColor(Some(color)) => color.to_string(),
        FieldRef::FixedColor(None) => String::new(),
        FieldRef::OneOf(_) => String::new(),
        FieldRef::Rows(rows) => rows.len().to_string(),
        FieldRef::Keyed(rows) => rows.len().to_string(),
        FieldRef::Nested(_) | FieldRef::Toggle(_) | FieldRef::Action(_) => String::new(),
        FieldRef::Actions(actions) => actions.len().to_string(),
    }
}

fn count_text(count: usize) -> String {
    if count == 0 {
        String::new()
    } else {
        count.to_string()
    }
}

/// The icon one action row paints.
pub fn icon_for(action: &Action) -> ActionIconSpec {
    match &action.kind {
        ActionKind::Press(press) => match press.input {
            PressInput::Key(key) => match key.mouse_button() {
                Some(button) => ActionIconSpec::Mouse(button),
                None => ActionIconSpec::Key {
                    label: key_label(key),
                    pressed: !matches!(press.state, PressState::Up),
                },
            },
            PressInput::Button(button) => ActionIconSpec::Mouse(button),
        },
        ActionKind::LoopJump(jump) => ActionIconSpec::Glyph(match jump.mode {
            LoopJumpMode::Break => "⏹",
            LoopJumpMode::Continue => "⏭",
        }),
        _ => ActionIconSpec::for_type(action.action_type()),
    }
}

fn key_label(key: sqyre_domain::Key) -> String {
    use sqyre_domain::Key;
    let named = match key {
        Key::Ctrl | Key::RCtrl => "Ctrl",
        Key::Shift | Key::RShift => "Shift",
        Key::Alt | Key::RAlt => "Alt",
        Key::Cmd | Key::RCmd => "Super",
        Key::PageDown => "PgDn",
        Key::PageUp => "PgUp",
        Key::Backspace => "Bksp",
        Key::Delete => "Del",
        Key::Esc => "Esc",
        Key::Enter => "Enter",
        Key::Space => "Spc",
        Key::Tab => "Tab",
        Key::Insert => "Ins",
        Key::CapsLock => "Caps",
        Key::Minus => "-",
        Key::Equal => "=",
        Key::Up => "↑",
        Key::Down => "↓",
        Key::Left => "←",
        Key::Right => "→",
        _ => {
            let name = key.as_str();
            let mut chars = name.chars();
            return match chars.next() {
                Some(first) => first.to_uppercase().chain(chars.take(3)).collect(),
                None => "?".to_string(),
            };
        }
    };
    named.to_string()
}
