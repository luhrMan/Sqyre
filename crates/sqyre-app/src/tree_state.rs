//! Macro-tree editing UX: selection, undo/redo, drag gestures, clipboard.

use crate::tree_history::TreeHistory;
use eframe::egui;
use sqyre_domain::{collect_known_variable_names, ActionId, KnownVariableNames, Macro};
use sqyre_ui::action_tooltip::TooltipState;
use sqyre_ui::model::SummaryPill;
use sqyre_ui::tree::swipe::SwipeSettle;
use std::collections::{HashMap, HashSet};

/// Active pointer gesture on the macro tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TreeDragMode {
    #[default]
    Idle,
    Reorder,
    Scroll,
    /// Horizontal swipe on an action row: right deletes, left opens the editor.
    Swipe(ActionId),
}

pub(crate) struct TreeState {
    /// Currently selected action ids in the macro tree (egui tree node ids).
    /// Empty = none; order matches TreeView (last is the primary for insert/paste).
    pub(crate) selected_actions: Vec<ActionId>,
    /// Per-macro undo/redo stacks keyed by macro name.
    pub(crate) histories: HashMap<String, TreeHistory>,
    /// Process-local action clipboard (one or more YAML maps without UIDs).
    pub(crate) clipboard: Option<Vec<serde_yaml::Mapping>>,
    /// Branches that were collapsed before execution expand.
    pub(crate) pre_exec_closed: HashSet<ActionId>,
    /// True while branches are force-opened for the active run.
    pub(crate) exec_fully_expanded: bool,
    /// Last action scrolled into view for execution highlight follow.
    pub(crate) last_exec_follow: Option<ActionId>,
    /// Prior-frame icon/pill rects; used to decide reorder vs drag-scroll.
    pub(crate) drag_handles: Vec<egui::Rect>,
    /// Prior-frame tree row rects; swipe target lookup.
    pub(crate) swipe_rows: Vec<(ActionId, egui::Rect)>,
    /// Finger travel (x) of the active swipe; egui drops `press_origin` on release.
    pub(crate) swipe_dx: f32,
    /// Row easing back (cancel / edit) or sliding out (delete) after a swipe.
    pub(crate) swipe_settle: Option<SwipeSettle>,
    /// Active pointer gesture on the macro tree (idle / reorder / drag-scroll / swipe).
    pub(crate) drag_mode: TreeDragMode,
    /// Vertical coast velocity after a drag-scroll release (points/sec).
    pub(crate) scroll_vel: f32,
    pub(crate) tooltip: TooltipState,
    /// Bumped on tree/variable edits; keys paint caches below.
    pub(crate) paint_revision: u64,
    /// Cached known-vars for the selected macro at `paint_revision`.
    pub(crate) known_vars_cache: Option<(String, u64, KnownVariableNames)>,
    /// Cached summary pills per action at `paint_revision`.
    pub(crate) pills_cache: HashMap<ActionId, (u64, Vec<SummaryPill>)>,
}

impl Default for TreeState {
    fn default() -> Self {
        Self {
            selected_actions: Vec::new(),
            histories: HashMap::new(),
            clipboard: None,
            pre_exec_closed: HashSet::new(),
            exec_fully_expanded: false,
            last_exec_follow: None,
            drag_handles: Vec::new(),
            swipe_rows: Vec::new(),
            swipe_dx: 0.0,
            swipe_settle: None,
            drag_mode: TreeDragMode::Idle,
            scroll_vel: 0.0,
            tooltip: TooltipState::Hidden,
            paint_revision: 0,
            known_vars_cache: None,
            pills_cache: HashMap::new(),
        }
    }
}

impl TreeState {
    /// Drop idle-frame caches after the macro tree or variable decls change.
    pub(crate) fn invalidate_paint_cache(&mut self) {
        self.paint_revision = self.paint_revision.wrapping_add(1);
        self.known_vars_cache = None;
        self.pills_cache.clear();
    }

    /// Known variables for `macro_`, recomputed only when the paint revision or name changes.
    pub(crate) fn known_vars_cached(&mut self, macro_: &Macro) -> &KnownVariableNames {
        let rev = self.paint_revision;
        let stale = match &self.known_vars_cache {
            Some((name, cached_rev, _)) => name != &macro_.name || *cached_rev != rev,
            None => true,
        };
        if stale {
            self.known_vars_cache = Some((
                macro_.name.clone(),
                rev,
                collect_known_variable_names(macro_),
            ));
        }
        &self.known_vars_cache.as_ref().expect("just filled").2
    }
}
