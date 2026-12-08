//! Add Action picker row order.
//!
//! Category labels come from taxonomy [`sqyre_domain::ActionType::color_category`]
//! so the picker and Appearance color buckets share one IA (no divergent lookup
//! table).

use sqyre_domain::ActionTemplate;

/// Picker category order (labels match taxonomy `color_category` / Appearance).
pub(crate) const ACTION_PICKER_CATEGORIES: &[&str] = &[
    "Mouse & Keyboard",
    "Detection",
    "Variables",
    "Control flow",
    "Wait",
    "Miscellaneous",
];

/// Templates grouped by [`ACTION_PICKER_CATEGORIES`], table order within each.
pub(crate) fn templates_by_category(templates: &[ActionTemplate]) -> Vec<&ActionTemplate> {
    let mut ordered: Vec<&ActionTemplate> = templates.iter().collect();
    ordered.sort_by_key(|t| {
        ACTION_PICKER_CATEGORIES
            .iter()
            .position(|c| *c == t.action_type.color_category())
            .unwrap_or(ACTION_PICKER_CATEGORIES.len())
    });
    ordered
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::{
        action_templates, ActionType, ACTION_COLOR_CATEGORIES, ACTION_COLOR_KEY_DEFAULT,
        ACTION_COLOR_KEY_WAIT,
    };

    #[test]
    fn control_flow_picker_buckets() {
        for t in [
            ActionType::Loop,
            ActionType::ForEachRow,
            ActionType::ForEachCell,
            ActionType::Conditional,
            ActionType::LoopJump,
        ] {
            assert_eq!(t.color_category(), "Control flow", "{t:?}");
        }
        assert_eq!(ActionType::NavigateSelect.color_category(), "Miscellaneous");
        assert_eq!(ActionType::NavigateKey.color_category(), "Miscellaneous");
    }

    #[test]
    fn wait_pause_picker_bucket_matches_appearance() {
        assert_eq!(ActionType::Wait.color_category(), "Wait");
        assert!(ACTION_PICKER_CATEGORIES.contains(&"Wait"));
        assert!(
            ACTION_COLOR_CATEGORIES
                .iter()
                .any(|&(key, label)| key == ACTION_COLOR_KEY_WAIT && label == "Wait"),
            "Appearance must keep a Wait color row"
        );
    }

    #[test]
    fn every_type_has_a_picker_column() {
        for &t in ActionType::ALL {
            let cat = t.color_category();
            assert!(
                ACTION_PICKER_CATEGORIES.contains(&cat),
                "picker category {cat:?} for {t:?} missing from ACTION_PICKER_CATEGORIES"
            );
        }
    }

    #[test]
    fn templates_group_by_category_then_keep_table_order() {
        let templates = action_templates();
        let ordered = templates_by_category(&templates);
        assert_eq!(ordered.len(), templates.len());
        let mut last = 0usize;
        for t in &ordered {
            let pos = ACTION_PICKER_CATEGORIES
                .iter()
                .position(|c| *c == t.action_type.color_category())
                .unwrap_or(usize::MAX);
            assert!(
                pos >= last,
                "category order regressed at {:?}",
                t.action_type
            );
            last = pos;
        }
    }

    #[test]
    fn picker_columns_match_appearance_labels() {
        let appearance: Vec<&str> = ACTION_COLOR_CATEGORIES
            .iter()
            .filter(|(key, _)| *key != ACTION_COLOR_KEY_DEFAULT)
            .map(|(_, label)| *label)
            .collect();
        assert_eq!(
            ACTION_PICKER_CATEGORIES,
            appearance.as_slice(),
            "picker columns must match Appearance category labels (minus Default)"
        );
    }
}
