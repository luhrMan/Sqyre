//! A run's text: `{variable}` expansion, numbers and conditions.

use sqyre_next_domain::{
    expand_variable_refs, kind, resolve_scalar_int, varref, Condition, ConditionClause,
    ConditionOperator, EntityName, ItemRef, ItemTarget, MatchMode, NameKey, ResolveError,
    ScalarValue, VariableStore,
};
use std::cmp::Ordering;

/// `text` with each `{variable}` replaced by its value.
pub(crate) fn expand(text: &str, vars: &VariableStore) -> Result<String, ResolveError> {
    expand_variable_refs(text, vars)
}

/// A number field's value: a literal, a `{variable}` or arithmetic.
pub(crate) fn int(value: &ScalarValue, vars: &VariableStore) -> Result<i32, ResolveError> {
    resolve_scalar_int(value, vars)
}

/// Whether `condition` holds: every clause, or any one. A condition with
/// no clause holds.
pub(crate) fn holds(condition: &Condition, vars: &VariableStore) -> Result<bool, ResolveError> {
    if condition.clauses.is_empty() {
        return Ok(true);
    }
    let any = condition.match_mode == MatchMode::Any;
    for clause in &condition.clauses {
        if clause_holds(clause, vars)? == any {
            return Ok(any);
        }
    }
    Ok(!any)
}

fn clause_holds(clause: &ConditionClause, vars: &VariableStore) -> Result<bool, ResolveError> {
    let op = clause.operator;
    if op.reads_variable_name() {
        let raw = clause.left.as_display();
        let name = varref::whole(&raw).unwrap_or(raw.trim());
        return Ok(vars.get(&NameKey::of(name)).is_some());
    }
    let left = expand(&clause.left.as_display(), vars)?;
    if op == ConditionOperator::IsEmpty {
        return Ok(left.trim().is_empty());
    }
    let right = expand(&clause.right.as_display(), vars)?;
    Ok(match op {
        ConditionOperator::Equals => left == right,
        ConditionOperator::NotEquals => left != right,
        ConditionOperator::Contains => left.contains(&right),
        ConditionOperator::StartsWith => left.starts_with(&right),
        ConditionOperator::EndsWith => left.ends_with(&right),
        ConditionOperator::LessThan => order(&left, &right).is_lt(),
        ConditionOperator::LessOrEqual => order(&left, &right).is_le(),
        ConditionOperator::GreaterThan => order(&left, &right).is_gt(),
        ConditionOperator::GreaterOrEqual => order(&left, &right).is_ge(),
        ConditionOperator::IsSet | ConditionOperator::IsEmpty => {
            unreachable!("the unary operators returned above")
        }
    })
}

/// As numbers when both sides are numbers, else as text.
fn order(left: &str, right: &str) -> Ordering {
    match (left.trim().parse::<f64>(), right.trim().parse::<f64>()) {
        (Ok(a), Ok(b)) => a.partial_cmp(&b).unwrap_or(Ordering::Equal),
        _ => left.cmp(right),
    }
}

/// An Image Search's items: each target as saved, a `{variable}` read as
/// one reference per line. A line that is not an item is skipped.
pub(crate) fn item_targets(targets: &[ItemRef], vars: &VariableStore) -> Vec<ItemTarget> {
    let mut out = Vec::new();
    for target in targets {
        match target {
            ItemRef::Item(item) => out.push(item.clone()),
            ItemRef::Var(name) => {
                let Some(value) = vars.get(name.key()) else {
                    continue;
                };
                for line in value.as_display().lines().map(str::trim) {
                    if let ItemRef::Item(item) = ItemRef::parse(line) {
                        out.push(item);
                    }
                }
            }
            ItemRef::Malformed(_) => {}
        }
    }
    out
}

/// Write `value` into `name`, unless the output is left empty.
pub(crate) fn set_output(
    vars: &mut VariableStore,
    name: &EntityName<kind::Variable>,
    value: ScalarValue,
) {
    if !name.is_empty() {
        vars.set(name.clone(), value);
    }
}

#[cfg(test)]
mod tests;
