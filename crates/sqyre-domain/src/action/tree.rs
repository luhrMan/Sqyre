//! Action tree navigation and edits: find, insert, move and nudge actions
//! in a macro's tree. A list in the tree is a [`TreeNodeRef`]: an action's
//! own children, or its Else list. Where a drop lands between rows is the
//! tree view's to say; these edits take the list and a slot in it.

use super::model::Action;
use super::ActionType;
use crate::{kind, EntityId};
use thiserror::Error;

/// Failure inserting or moving a node in an action tree.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum TreeError {
    #[error("parent action {0:?} not found")]
    ParentNotFound(EntityId<kind::Action>),
    #[error("source action {0:?} not found")]
    SourceNotFound(EntityId<kind::Action>),
    #[error("drop target is not a branch")]
    NotABranch,
    #[error("else drop target has no else branch")]
    NoElseBranch,
    #[error("before-sibling not found")]
    BeforeSiblingNotFound,
    #[error("after-sibling not found")]
    AfterSiblingNotFound,
    #[error("drop sibling not found")]
    DropSiblingNotFound,
    #[error("cannot drop onto self")]
    DropOntoSelf,
    #[error("cannot drop into own descendant")]
    DropIntoDescendant,
    #[error("{} cannot go under {}", child.label(), parent.label())]
    InvalidPlacement {
        child: ActionType,
        parent: ActionType,
    },
}

/// Whether a `child` action may sit directly inside `parent`.
///
/// A Navigate Key goes only directly inside a Navigate Select, and a
/// Navigate Select holds only Navigate Keys. Everything else may go
/// anywhere its parent allows.
pub fn placement_allows(parent: ActionType, child: ActionType) -> bool {
    let key_has_select_parent =
        child != ActionType::NavigateKey || parent == ActionType::NavigateSelect;
    let select_holds_only_keys =
        parent != ActionType::NavigateSelect || child == ActionType::NavigateKey;
    key_has_select_parent && select_holds_only_keys
}

/// A list in an action tree: an action's own children, or its Else list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeNodeRef {
    Action(EntityId<kind::Action>),
    ElseFolder { parent_id: EntityId<kind::Action> },
}

impl TreeNodeRef {
    /// The action that holds the list.
    pub fn owner(self) -> EntityId<kind::Action> {
        match self {
            Self::Action(id) | Self::ElseFolder { parent_id: id } => id,
        }
    }
}

/// Where in a list an action goes: an end, or beside a sibling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InsertSlot {
    First,
    Last,
    Before(EntityId<kind::Action>),
    After(EntityId<kind::Action>),
}

impl Action {
    pub fn find_by_id(&self, id: EntityId<kind::Action>) -> Option<&Action> {
        if self.id == id {
            return Some(self);
        }
        for child in self.children() {
            if let Some(found) = child.find_by_id(id) {
                return Some(found);
            }
        }
        if let Some(else_kids) = self.else_children() {
            for child in else_kids {
                if let Some(found) = child.find_by_id(id) {
                    return Some(found);
                }
            }
        }
        None
    }

    pub fn find_by_id_mut(&mut self, id: EntityId<kind::Action>) -> Option<&mut Action> {
        if self.id == id {
            return Some(self);
        }
        let path = self.find_child_path(id)?;
        Self::follow_child_path_mut(self, &path)
    }

    /// Path of `(in_else_list, index)` steps from this node to a descendant.
    fn find_child_path(&self, id: EntityId<kind::Action>) -> Option<Vec<(bool, usize)>> {
        for (i, child) in self.children().iter().enumerate() {
            if child.id == id {
                return Some(vec![(false, i)]);
            }
            if let Some(mut sub) = child.find_child_path(id) {
                sub.insert(0, (false, i));
                return Some(sub);
            }
        }
        if let Some(else_kids) = self.else_children() {
            for (i, child) in else_kids.iter().enumerate() {
                if child.id == id {
                    return Some(vec![(true, i)]);
                }
                if let Some(mut sub) = child.find_child_path(id) {
                    sub.insert(0, (true, i));
                    return Some(sub);
                }
            }
        }
        None
    }

    /// Walk `path` from `node`. Returns `None` if a step does not exist, so a
    /// stale path misses instead of panicking.
    fn follow_child_path_mut<'a>(
        node: &'a mut Action,
        path: &[(bool, usize)],
    ) -> Option<&'a mut Action> {
        let mut cur = node;
        for &(in_else, index) in path {
            let list = if in_else {
                cur.else_children_mut()?
            } else {
                cur.children_mut()?
            };
            cur = list.get_mut(index)?;
        }
        Some(cur)
    }

    /// Remove a descendant by id (not self). Returns the detached node.
    pub fn remove_by_id(&mut self, id: EntityId<kind::Action>) -> Option<Action> {
        let path = self.find_child_path(id)?;
        Self::remove_at_path(self, &path)
    }

    fn remove_at_path(node: &mut Action, path: &[(bool, usize)]) -> Option<Action> {
        let [(in_else, index)] = path else {
            let &(in_else, index) = path.first()?;
            let child = {
                let list = if in_else {
                    node.else_children_mut()?
                } else {
                    node.children_mut()?
                };
                list.get_mut(index)?
            };
            return Self::remove_at_path(child, &path[1..]);
        };
        let list = if *in_else {
            node.else_children_mut()?
        } else {
            node.children_mut()?
        };
        (*index < list.len()).then(|| list.remove(*index))
    }

    /// True if `id` is this node or any descendant (then or else).
    pub fn contains_id(&self, id: EntityId<kind::Action>) -> bool {
        self.find_by_id(id).is_some()
    }

    /// The list `id` sits in, when it is a descendant of this node.
    pub fn containing_list(&self, id: EntityId<kind::Action>) -> Option<TreeNodeRef> {
        for child in self.children() {
            if child.id == id {
                return Some(TreeNodeRef::Action(self.id));
            }
            if let Some(list) = child.containing_list(id) {
                return Some(list);
            }
        }
        if let Some(else_kids) = self.else_children() {
            for child in else_kids {
                if child.id == id {
                    return Some(TreeNodeRef::ElseFolder { parent_id: self.id });
                }
                if let Some(list) = child.containing_list(id) {
                    return Some(list);
                }
            }
        }
        None
    }

    /// The actions in list `at`.
    fn list(&self, at: TreeNodeRef) -> Result<&[Action], TreeError> {
        let owner = self
            .find_by_id(at.owner())
            .ok_or(TreeError::ParentNotFound(at.owner()))?;
        match at {
            TreeNodeRef::Action(_) if owner.is_branch() => Ok(owner.children()),
            TreeNodeRef::Action(_) => Err(TreeError::NotABranch),
            TreeNodeRef::ElseFolder { .. } => owner.else_children().ok_or(TreeError::NoElseBranch),
        }
    }

    fn list_mut(&mut self, at: TreeNodeRef) -> Result<&mut Vec<Action>, TreeError> {
        let owner = self
            .find_by_id_mut(at.owner())
            .ok_or(TreeError::ParentNotFound(at.owner()))?;
        match at {
            TreeNodeRef::Action(_) => owner.children_mut().ok_or(TreeError::NotABranch),
            TreeNodeRef::ElseFolder { .. } => {
                owner.else_children_mut().ok_or(TreeError::NoElseBranch)
            }
        }
    }

    /// Check that list `at` exists and `slot` names a sibling in it.
    fn check_insert_location(&self, at: TreeNodeRef, slot: InsertSlot) -> Result<(), TreeError> {
        let list = self.list(at)?;
        match slot {
            InsertSlot::First | InsertSlot::Last => Ok(()),
            InsertSlot::Before(sib) => list
                .iter()
                .any(|c| c.id == sib)
                .then_some(())
                .ok_or(TreeError::BeforeSiblingNotFound),
            InsertSlot::After(sib) => list
                .iter()
                .any(|c| c.id == sib)
                .then_some(())
                .ok_or(TreeError::AfterSiblingNotFound),
        }
    }

    /// Check that a `child` may sit directly in list `at`.
    fn check_placement(&self, at: TreeNodeRef, child: ActionType) -> Result<(), TreeError> {
        let parent = self
            .find_by_id(at.owner())
            .ok_or(TreeError::ParentNotFound(at.owner()))?
            .action_type();
        if placement_allows(parent, child) {
            Ok(())
        } else {
            Err(TreeError::InvalidPlacement { child, parent })
        }
    }

    /// Insert `child` into list `at` at `slot`.
    pub fn insert_at(
        &mut self,
        at: TreeNodeRef,
        slot: InsertSlot,
        child: Action,
    ) -> Result<(), TreeError> {
        self.check_insert_location(at, slot)?;
        self.check_placement(at, child.action_type())?;
        let children = self.list_mut(at)?;
        match slot {
            InsertSlot::First => children.insert(0, child),
            InsertSlot::Last => children.push(child),
            InsertSlot::Before(sib) => {
                let i = children
                    .iter()
                    .position(|c| c.id == sib)
                    .ok_or(TreeError::BeforeSiblingNotFound)?;
                children.insert(i, child);
            }
            InsertSlot::After(sib) => {
                let i = children
                    .iter()
                    .position(|c| c.id == sib)
                    .ok_or(TreeError::AfterSiblingNotFound)?;
                children.insert(i + 1, child);
            }
        }
        Ok(())
    }

    /// Move `source_id` into list `at` at `slot`. Rejects self-drops and
    /// dropping a node into its own descendant.
    pub fn move_action(
        &mut self,
        source_id: EntityId<kind::Action>,
        at: TreeNodeRef,
        slot: InsertSlot,
    ) -> Result<(), TreeError> {
        self.move_actions(&[source_id], at, slot)
    }

    /// Move several nodes into list `at` at `slot`, preserving `source_ids` order.
    ///
    /// Removes every source first, then inserts so sequential Before/After slots do not
    /// reverse relative order. Skips this node (the tree's root) and duplicate ids.
    /// A refused move leaves the tree unchanged.
    pub fn move_actions(
        &mut self,
        source_ids: &[EntityId<kind::Action>],
        at: TreeNodeRef,
        slot: InsertSlot,
    ) -> Result<(), TreeError> {
        let original = self.clone();
        let result = self.try_move_actions(source_ids, at, slot);
        if result.is_err() {
            *self = original;
        }
        result
    }

    fn try_move_actions(
        &mut self,
        source_ids: &[EntityId<kind::Action>],
        at: TreeNodeRef,
        slot: InsertSlot,
    ) -> Result<(), TreeError> {
        let sources = self.movable_sources(source_ids);
        if sources.is_empty() {
            return Ok(());
        }
        for &source_id in &sources {
            if source_id == at.owner() {
                return Err(TreeError::DropOntoSelf);
            }
            if let Some(src) = self.find_by_id(source_id) {
                if src.contains_id(at.owner()) {
                    return Err(TreeError::DropIntoDescendant);
                }
            }
        }

        // Dropping Before/After a source that is itself moving is a no-op for a
        // single-node move; with multiple sources, resolve to a non-moving sibling.
        let slot = match slot {
            InsertSlot::Before(id) | InsertSlot::After(id) if sources.contains(&id) => {
                if sources.len() == 1 && sources[0] == id {
                    return Ok(());
                }
                resolve_slot_around_moving_sources(self, at, slot, &sources)?
            }
            other => other,
        };

        // Validate insert before detaching: a failed insert after remove would
        // drop the nodes.
        self.check_insert_location(at, slot)?;
        for &source_id in &sources {
            let source = self
                .find_by_id(source_id)
                .ok_or(TreeError::SourceNotFound(source_id))?;
            self.check_placement(at, source.action_type())?;
        }

        let mut nodes = Vec::with_capacity(sources.len());
        for source_id in sources {
            let node = self
                .remove_by_id(source_id)
                .ok_or(TreeError::SourceNotFound(source_id))?;
            nodes.push(node);
        }

        match slot {
            InsertSlot::First => {
                for node in nodes.drain(..).rev() {
                    self.insert_at(at, InsertSlot::First, node)?;
                }
            }
            InsertSlot::Last => {
                for node in nodes.drain(..) {
                    self.insert_at(at, InsertSlot::Last, node)?;
                }
            }
            InsertSlot::Before(sib) => {
                let mut anchor = InsertSlot::Before(sib);
                for node in nodes.drain(..) {
                    let id = node.id;
                    self.insert_at(at, anchor, node)?;
                    anchor = InsertSlot::After(id);
                }
            }
            InsertSlot::After(sib) => {
                let mut anchor = InsertSlot::After(sib);
                for node in nodes.drain(..) {
                    let id = node.id;
                    self.insert_at(at, anchor, node)?;
                    anchor = InsertSlot::After(id);
                }
            }
        }
        Ok(())
    }

    /// The list `id` sits in and the ordered ids of that list.
    fn sibling_context(
        &self,
        id: EntityId<kind::Action>,
    ) -> Option<(TreeNodeRef, Vec<EntityId<kind::Action>>)> {
        let at = self.containing_list(id)?;
        let ids = self.list(at).ok()?.iter().map(|c| c.id).collect();
        Some((at, ids))
    }

    /// Unique movable sources in order: skips this node (the root) and dupes.
    fn movable_sources(&self, ids: &[EntityId<kind::Action>]) -> Vec<EntityId<kind::Action>> {
        let mut seen = std::collections::HashSet::new();
        ids.iter()
            .copied()
            .filter(|&id| id != self.id && seen.insert(id))
            .collect()
    }

    /// The actions among `ids` that sit inside no other of them, in tree
    /// order: what a copy, delete or move of `ids` acts on, since each
    /// brings what is inside it. The root is never one.
    pub fn outermost(&self, ids: &[EntityId<kind::Action>]) -> Vec<&Action> {
        fn visit<'a>(
            action: &'a Action,
            ids: &[EntityId<kind::Action>],
            out: &mut Vec<&'a Action>,
        ) {
            for child in action
                .children()
                .iter()
                .chain(action.else_children().unwrap_or(&[]))
            {
                if ids.contains(&child.id) {
                    out.push(child);
                } else {
                    visit(child, ids, out);
                }
            }
        }
        let mut out = Vec::new();
        visit(self, ids, &mut out);
        out
    }

    /// Plan a one-slot sibling shift for `ids` (`up` = toward the start of the list).
    ///
    /// All ids must share a sibling list. Sources are returned in sibling order.
    pub fn sibling_nudge_plan(
        &self,
        ids: &[EntityId<kind::Action>],
        up: bool,
    ) -> Option<(Vec<EntityId<kind::Action>>, TreeNodeRef, InsertSlot)> {
        let mut sources = self.movable_sources(ids);
        if sources.is_empty() {
            return None;
        }
        let (at, siblings) = self.sibling_context(sources[0])?;
        if !sources.iter().all(|id| siblings.contains(id)) {
            return None;
        }
        sources.sort_by_key(|&id| siblings.iter().position(|&s| s == id).unwrap_or(usize::MAX));
        let last = *sources.last()?;
        let min = siblings.iter().position(|&s| s == sources[0])?;
        let max = siblings.iter().position(|&s| s == last)?;
        let slot = if up {
            if min == 0 {
                return None;
            }
            InsertSlot::Before(siblings[min - 1])
        } else {
            if max + 1 >= siblings.len() {
                return None;
            }
            InsertSlot::After(siblings[max + 1])
        };
        Some((sources, at, slot))
    }

    /// Shift `ids` one slot among their shared siblings. Returns whether the tree changed.
    pub fn nudge_siblings(&mut self, ids: &[EntityId<kind::Action>], up: bool) -> bool {
        let Some((sources, at, slot)) = self.sibling_nudge_plan(ids, up) else {
            return false;
        };
        self.move_actions(&sources, at, slot).is_ok()
    }

    pub fn walk<F: FnMut(&Action)>(&self, f: &mut F) {
        f(self);
        for child in self.children() {
            child.walk(f);
        }
        if let Some(else_kids) = self.else_children() {
            for child in else_kids {
                child.walk(f);
            }
        }
    }

    pub fn walk_mut<F: FnMut(&mut Action)>(&mut self, f: &mut F) {
        f(self);
        if let Some(children) = self.children_mut() {
            for child in children.iter_mut() {
                child.walk_mut(f);
            }
        }
        if let Some(else_kids) = self.else_children_mut() {
            for child in else_kids.iter_mut() {
                child.walk_mut(f);
            }
        }
    }
}

/// When the drop marker is Before/After a node that is also moving, pick a
/// stable sibling (or First/Last) that will still exist after sources detach.
fn resolve_slot_around_moving_sources(
    root: &Action,
    at: TreeNodeRef,
    slot: InsertSlot,
    sources: &[EntityId<kind::Action>],
) -> Result<InsertSlot, TreeError> {
    let children: Vec<EntityId<kind::Action>> = root.list(at)?.iter().map(|c| c.id).collect();
    let source_set: std::collections::HashSet<_> = sources.iter().copied().collect();
    let (anchor_id, after) = match slot {
        InsertSlot::Before(id) => (id, false),
        InsertSlot::After(id) => (id, true),
        other => return Ok(other),
    };
    let Some(idx) = children.iter().position(|&id| id == anchor_id) else {
        return Err(TreeError::DropSiblingNotFound);
    };
    if after {
        // Find first non-moving sibling after the anchor block of movers.
        let mut i = idx + 1;
        while i < children.len() && source_set.contains(&children[i]) {
            i += 1;
        }
        if i < children.len() {
            // Insert before that survivor so movers land where the marker was.
            Ok(InsertSlot::Before(children[i]))
        } else {
            // Scan backward for a non-moving sibling to place After.
            let mut j = idx;
            while j > 0 && source_set.contains(&children[j - 1]) {
                j -= 1;
            }
            if j > 0 && !source_set.contains(&children[j - 1]) {
                Ok(InsertSlot::After(children[j - 1]))
            } else if !source_set.contains(&children[0]) && children[0] != anchor_id {
                Ok(InsertSlot::Before(children[0]))
            } else {
                Ok(InsertSlot::Last)
            }
        }
    } else {
        // Before(anchor): find last non-moving sibling before the mover block.
        let mut i = idx;
        while i > 0 && source_set.contains(&children[i - 1]) {
            i -= 1;
        }
        if i > 0 {
            Ok(InsertSlot::After(children[i - 1]))
        } else {
            let mut j = idx;
            while j < children.len() && source_set.contains(&children[j]) {
                j += 1;
            }
            if j < children.len() {
                Ok(InsertSlot::Before(children[j]))
            } else {
                Ok(InsertSlot::First)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::ActionFlags;
    use crate::Conditional;
    use crate::Loop;
    use crate::Millis;
    use crate::{
        kind, root_loop, Action, ActionKind, ActionType, Condition, DetectionBranch, EntityId,
        InsertSlot, ScalarValue, TreeError, TreeNodeRef,
    };

    fn detect_action(id: EntityId<kind::Action>, then_id: EntityId<kind::Action>) -> Action {
        Action {
            id,
            flags: ActionFlags::default(),
            kind: ActionKind::FindPixel(Box::new(crate::FindPixel {
                target_color: crate::Rgb::WHITE.into(),
                detection: DetectionBranch {
                    subactions: vec![wait(then_id)],
                    ..Default::default()
                },
                ..Default::default()
            })),
        }
    }

    fn wait(id: EntityId<kind::Action>) -> Action {
        Action {
            id,
            flags: ActionFlags::default(),
            kind: ActionKind::timed_wait(Millis(ScalarValue::Int(1))),
        }
    }

    #[test]
    fn detection_else_insert_and_walk() {
        let detection_id = EntityId::new();
        let then_id = EntityId::new();
        let else_id = EntityId::new();
        let mut root = root_loop(vec![detect_action(detection_id, then_id)]);
        root.insert_at(
            TreeNodeRef::ElseFolder {
                parent_id: detection_id,
            },
            InsertSlot::Last,
            wait(else_id),
        )
        .unwrap();
        assert!(root.find_by_id(else_id).is_some());
        assert_eq!(
            root.containing_list(else_id),
            Some(TreeNodeRef::ElseFolder {
                parent_id: detection_id
            }),
        );
        let mut seen = Vec::new();
        root.walk(&mut |a| seen.push(a.id));
        assert!(seen.contains(&else_id));
    }

    #[test]
    fn conditional_else_insert_and_run_path() {
        let cond_id = EntityId::new();
        let else_id = EntityId::new();
        let mut root = root_loop(vec![Action {
            id: cond_id,
            flags: ActionFlags::default(),
            kind: ActionKind::Conditional(Conditional {
                name: String::new(),
                condition: Condition::default(),
                subactions: Vec::new(),
                else_actions: Vec::new(),
            }),
        }]);
        root.insert_at(
            TreeNodeRef::ElseFolder { parent_id: cond_id },
            InsertSlot::First,
            wait(else_id),
        )
        .unwrap();
        match &root.children()[0].kind {
            ActionKind::Conditional(Conditional { else_actions, .. }) => {
                assert_eq!(else_actions.len(), 1);
                assert_eq!(else_actions[0].id, else_id);
            }
            other => panic!("expected Conditional, got {other:?}"),
        }
    }

    #[test]
    fn move_action_reorders_siblings() {
        let a = EntityId::new();
        let b = EntityId::new();
        let c = EntityId::new();
        let mut root = root_loop(vec![wait(a), wait(b), wait(c)]);
        root.move_action(c, TreeNodeRef::Action(root.id), InsertSlot::Before(a))
            .unwrap();
        let ids: Vec<_> = root.children().iter().map(|x| x.id).collect();
        assert_eq!(ids, vec![c, a, b]);
    }

    #[test]
    fn move_actions_preserves_order_after_sibling() {
        let a = EntityId::new();
        let b = EntityId::new();
        let c = EntityId::new();
        let d = EntityId::new();
        let mut root = root_loop(vec![wait(a), wait(b), wait(c), wait(d)]);
        root.move_actions(&[b, c], TreeNodeRef::Action(root.id), InsertSlot::After(d))
            .unwrap();
        let ids: Vec<_> = root.children().iter().map(|x| x.id).collect();
        assert_eq!(ids, vec![a, d, b, c]);
    }

    #[test]
    fn move_actions_preserves_order_before_sibling() {
        let a = EntityId::new();
        let b = EntityId::new();
        let c = EntityId::new();
        let d = EntityId::new();
        let mut root = root_loop(vec![wait(a), wait(b), wait(c), wait(d)]);
        root.move_actions(&[c, d], TreeNodeRef::Action(root.id), InsertSlot::Before(a))
            .unwrap();
        let ids: Vec<_> = root.children().iter().map(|x| x.id).collect();
        assert_eq!(ids, vec![c, d, a, b]);
    }

    #[test]
    fn nudge_siblings_swaps_with_neighbor() {
        let a = EntityId::new();
        let b = EntityId::new();
        let c = EntityId::new();
        let mut root = root_loop(vec![wait(a), wait(b), wait(c)]);
        assert!(root.nudge_siblings(&[b], true));
        let ids: Vec<_> = root.children().iter().map(|x| x.id).collect();
        assert_eq!(ids, vec![b, a, c]);
        assert!(root.nudge_siblings(&[b], false));
        let ids: Vec<_> = root.children().iter().map(|x| x.id).collect();
        assert_eq!(ids, vec![a, b, c]);
    }

    #[test]
    fn nudge_siblings_noop_at_ends() {
        let a = EntityId::new();
        let b = EntityId::new();
        let mut root = root_loop(vec![wait(a), wait(b)]);
        assert!(!root.nudge_siblings(&[a], true));
        assert!(!root.nudge_siblings(&[b], false));
        assert!(!root.nudge_siblings(&[root.id], false));
        let ids: Vec<_> = root.children().iter().map(|x| x.id).collect();
        assert_eq!(ids, vec![a, b]);
    }

    #[test]
    fn nudge_siblings_moves_contiguous_block() {
        let a = EntityId::new();
        let b = EntityId::new();
        let c = EntityId::new();
        let d = EntityId::new();
        let mut root = root_loop(vec![wait(a), wait(b), wait(c), wait(d)]);
        assert!(root.nudge_siblings(&[b, c], false));
        let ids: Vec<_> = root.children().iter().map(|x| x.id).collect();
        assert_eq!(ids, vec![a, d, b, c]);
    }

    #[test]
    fn nudge_siblings_else_branch() {
        let detection_id = EntityId::new();
        let then_id = EntityId::new();
        let else_a = EntityId::new();
        let else_b = EntityId::new();
        let mut root = root_loop(vec![detect_action(detection_id, then_id)]);
        root.insert_at(
            TreeNodeRef::ElseFolder {
                parent_id: detection_id,
            },
            InsertSlot::Last,
            wait(else_a),
        )
        .unwrap();
        root.insert_at(
            TreeNodeRef::ElseFolder {
                parent_id: detection_id,
            },
            InsertSlot::Last,
            wait(else_b),
        )
        .unwrap();
        assert!(root.nudge_siblings(&[else_b], true));
        let else_ids: Vec<_> = root.children()[0]
            .else_children()
            .expect("else branch")
            .iter()
            .map(|x| x.id)
            .collect();
        assert_eq!(else_ids, vec![else_b, else_a]);
        assert_eq!(root.children()[0].children()[0].id, then_id);
    }

    #[test]
    fn move_with_missing_sibling_does_not_lose_source() {
        let a = EntityId::new();
        let b = EntityId::new();
        let ghost = EntityId::new();
        let mut root = root_loop(vec![wait(a), wait(b)]);
        let err = root
            .move_action(a, TreeNodeRef::Action(root.id), InsertSlot::Before(ghost))
            .unwrap_err();
        assert_eq!(err, TreeError::BeforeSiblingNotFound);
        let ids: Vec<_> = root.children().iter().map(|c| c.id).collect();
        assert_eq!(ids, vec![a, b], "failed move must leave the tree intact");
    }

    #[test]
    fn move_action_rejects_into_self_descendant() {
        let branch_id = EntityId::new();
        let child_id = EntityId::new();
        let mut root = root_loop(vec![Action {
            id: branch_id,
            flags: ActionFlags::default(),
            kind: ActionKind::Loop(Loop {
                name: "inner".into(),
                count: Some(crate::Count::Times(1)),
                condition: None,
                subactions: vec![wait(child_id)],
            }),
        }]);
        assert!(root
            .move_action(branch_id, TreeNodeRef::Action(branch_id), InsertSlot::Last)
            .is_err());
    }

    /// An Else branch's actions stay until its action is deleted
    /// (action-tree.md): disabling keeps them, deleting the parent
    /// takes them with it.
    #[test]
    fn deleting_a_parent_takes_its_else_children_with_it() {
        let mut conditional = Action::blank(ActionType::Conditional);
        let else_child = Action::blank(ActionType::Wait);
        let else_id = else_child.id;
        conditional
            .else_children_mut()
            .expect("else list")
            .push(else_child);
        let conditional_id = conditional.id;
        let mut root = root_loop(vec![conditional]);
        assert!(root.contains_id(else_id), "else child present before");

        let removed = root.remove_by_id(conditional_id).expect("parent removed");
        assert!(removed.contains_id(else_id), "the else child went with it");
        assert!(!root.contains_id(conditional_id), "parent gone");
        assert!(!root.contains_id(else_id), "else child gone with it");
    }

    #[test]
    fn navigate_key_goes_only_directly_under_navigate_select() {
        let mut root = root_loop(vec![]);
        let root_id = root.id;
        let err = root
            .insert_at(
                TreeNodeRef::Action(root_id),
                InsertSlot::Last,
                Action::blank(ActionType::NavigateKey),
            )
            .unwrap_err();
        assert_eq!(
            err,
            TreeError::InvalidPlacement {
                child: ActionType::NavigateKey,
                parent: root.action_type(),
            }
        );

        let select = Action::blank(ActionType::NavigateSelect);
        let select_id = select.id;
        root.insert_at(TreeNodeRef::Action(root_id), InsertSlot::Last, select)
            .unwrap();
        root.insert_at(
            TreeNodeRef::Action(select_id),
            InsertSlot::First,
            Action::blank(ActionType::NavigateKey),
        )
        .unwrap();
    }

    #[test]
    fn navigate_select_holds_only_navigate_keys() {
        let mut root = root_loop(vec![]);
        let root_id = root.id;
        let select = Action::blank(ActionType::NavigateSelect);
        let select_id = select.id;
        root.insert_at(TreeNodeRef::Action(root_id), InsertSlot::Last, select)
            .unwrap();
        let err = root
            .insert_at(
                TreeNodeRef::Action(select_id),
                InsertSlot::First,
                wait(EntityId::new()),
            )
            .unwrap_err();
        assert_eq!(
            err,
            TreeError::InvalidPlacement {
                child: ActionType::Wait,
                parent: ActionType::NavigateSelect,
            }
        );
    }

    #[test]
    fn misplaced_move_is_refused_without_detaching_source() {
        let mut select = Action::blank(ActionType::NavigateSelect);
        let key = Action::blank(ActionType::NavigateKey);
        let key_id = key.id;
        select.children_mut().expect("branch").push(key);
        let select_id = select.id;
        let mut root = root_loop(vec![select]);
        let root_id = root.id;
        let before = root.clone();

        let err = root
            .move_action(key_id, TreeNodeRef::Action(root_id), InsertSlot::Last)
            .unwrap_err();
        assert_eq!(
            err,
            TreeError::InvalidPlacement {
                child: ActionType::NavigateKey,
                parent: root.action_type(),
            }
        );
        assert_eq!(root, before);
        assert!(root
            .find_by_id(select_id)
            .expect("select")
            .children()
            .iter()
            .any(|c| c.id == key_id));
    }

    #[test]
    fn tree_error_display_and_reject_missing_parent() {
        let mut root = root_loop(vec![]);
        let missing = EntityId::new();
        let err = root
            .insert_at(
                TreeNodeRef::Action(missing),
                InsertSlot::Last,
                wait(EntityId::new()),
            )
            .unwrap_err();
        assert_eq!(err, TreeError::ParentNotFound(missing));
        assert!(err.to_string().contains("not found"));
        assert_eq!(TreeError::DropOntoSelf.to_string(), "cannot drop onto self");
    }
}
