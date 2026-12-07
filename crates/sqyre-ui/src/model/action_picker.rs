//! Add Action picker tile order.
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

/// Tile order for the Add Action picker grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum ActionPickerSort {
    /// [`ACTION_PICKER_CATEGORIES`] order; table order within each category.
    #[default]
    Category,
    NameAsc,
    NameDesc,
}

impl ActionPickerSort {
    pub(crate) const ALL: &'static [Self] = &[Self::Category, Self::NameAsc, Self::NameDesc];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Category => "Category",
            Self::NameAsc => "Name A→Z",
            Self::NameDesc => "Name Z→A",
        }
    }
}

/// Order filtered picker templates for the flat grid (`sort` semantics above).
/// Stable: equal keys keep the action-type-table order.
pub(crate) fn ordered_action_templates<'a>(
    templates: &[&'a ActionTemplate],
    sort: ActionPickerSort,
) -> Vec<&'a ActionTemplate> {
    let mut ordered = templates.to_vec();
    let name_key = |t: &&ActionTemplate| (t.label.to_ascii_lowercase(), t.action_type.key());
    match sort {
        ActionPickerSort::Category => ordered.sort_by_key(|t| {
            ACTION_PICKER_CATEGORIES
                .iter()
                .position(|c| *c == t.action_type.color_category())
                .unwrap_or(ACTION_PICKER_CATEGORIES.len())
        }),
        ActionPickerSort::NameAsc => ordered.sort_by_key(name_key),
        ActionPickerSort::NameDesc => ordered.sort_by_key(|t| std::cmp::Reverse(name_key(t))),
    }
    ordered
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::{
        action_templates, ActionTemplate, ActionType, ACTION_COLOR_CATEGORIES,
        ACTION_COLOR_KEY_DEFAULT, ACTION_COLOR_KEY_WAIT,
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
    fn ordered_templates_category_groups_then_keeps_table_order() {
        let templates = action_templates();
        let refs: Vec<&ActionTemplate> = templates.iter().collect();
        let ordered = ordered_action_templates(&refs, ActionPickerSort::Category);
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
    fn ordered_templates_name_sorts_by_label() {
        let templates = action_templates();
        let refs: Vec<&ActionTemplate> = templates.iter().collect();
        let asc = ordered_action_templates(&refs, ActionPickerSort::NameAsc);
        let desc = ordered_action_templates(&refs, ActionPickerSort::NameDesc);
        for pair in asc.windows(2) {
            assert!(
                pair[0].label.to_ascii_lowercase() <= pair[1].label.to_ascii_lowercase(),
                "A→Z broke at {} → {}",
                pair[0].label,
                pair[1].label
            );
        }
        for pair in desc.windows(2) {
            assert!(
                pair[0].label.to_ascii_lowercase() >= pair[1].label.to_ascii_lowercase(),
                "Z→A broke at {} → {}",
                pair[0].label,
                pair[1].label
            );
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
