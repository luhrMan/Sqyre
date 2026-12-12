//! Add Action picker row order: [`ActionCategory::ALL`] columns, table
//! order within each.

use sqyre_domain::ActionTypeMeta;

/// Taxonomy rows grouped by category, table order within each.
pub(crate) fn types_by_category(table: &[ActionTypeMeta]) -> Vec<&ActionTypeMeta> {
    let mut ordered: Vec<&ActionTypeMeta> = table.iter().collect();
    ordered.sort_by_key(|t| t.category);
    ordered
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::{action_type_table, ActionCategory, ActionType};

    #[test]
    fn control_flow_picker_buckets() {
        for t in [
            ActionType::Loop,
            ActionType::ForEachRow,
            ActionType::ForEachCell,
            ActionType::Conditional,
            ActionType::LoopJump,
        ] {
            assert_eq!(t.category(), ActionCategory::ControlFlow, "{t:?}");
        }
        assert_eq!(
            ActionType::NavigateSelect.category(),
            ActionCategory::Miscellaneous
        );
        assert_eq!(
            ActionType::NavigateKey.category(),
            ActionCategory::Miscellaneous
        );
        assert_eq!(ActionType::Wait.category(), ActionCategory::Wait);
    }

    #[test]
    fn types_group_by_category_then_keep_table_order() {
        let table = action_type_table();
        let ordered = types_by_category(table);
        assert_eq!(ordered.len(), table.len());
        for pair in ordered.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            assert!(
                a.category <= b.category,
                "{:?} before {:?}",
                a.action_type,
                b.action_type
            );
            if a.category == b.category {
                let pos = |t: ActionType| table.iter().position(|m| m.action_type == t);
                assert!(pos(a.action_type) < pos(b.action_type));
            }
        }
    }
}
