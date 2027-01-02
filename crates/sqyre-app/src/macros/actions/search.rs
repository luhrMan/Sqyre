//! The action tree's search (`action-tree.md`): the rows it finds.

#[cfg(test)]
mod tests;

use sqyre_ui::{name_matches, text_matches, TreeRow};

/// Whether `query` finds `row`: by its name, its type, or a value its pills
/// or its tooltip show. The names of its fields do not count, which every
/// action of its type has.
fn matches(query: &str, row: &TreeRow) -> bool {
    let named = |name: &str| name_matches(query, name);
    let holds = |text: &str| text_matches(query, text);
    let tip = row.tip.as_ref();
    named(&row.label)
        || tip.is_some_and(|tip| named(&tip.title))
        || row.pills.iter().any(|pill| holds(pill))
        || tip.is_some_and(|tip| tip.lines().any(|(_, value)| holds(value)))
        || row.targets_tip.iter().any(|group| {
            group.cells.iter().any(|(_, cell)| named(&cell.name))
                || group.others.iter().any(|item| holds(&item.to_wire()))
        })
}

/// The rows of the tree `rows` that `query` finds, each with the rows that
/// hold it; none while there is no query.
pub(super) fn found(rows: &[TreeRow], query: &str) -> Option<Vec<TreeRow>> {
    if query.trim().is_empty() {
        return None;
    }
    // From the end up, a row's holder is the next one at the level it hangs
    // from: one further out, or an Else's own, where its action stands.
    let mut holder: Option<usize> = None;
    let mut found: Vec<TreeRow> = Vec::new();
    for row in rows.iter().rev() {
        let is_root = row.depth == 0;
        if holder != Some(row.depth) && (is_root || !matches(query, row)) {
            continue;
        }
        holder = if row.continues() {
            Some(row.depth)
        } else {
            row.depth.checked_sub(1)
        };
        let mut row = row.clone();
        // One whose actions are all left out has nothing to open.
        row.is_dir = found.last().is_some_and(|next| row.holds(next));
        found.push(row);
    }
    found.reverse();
    Some(found)
}
