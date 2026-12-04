//! Shared entity pickers: item icon grids, point / search-area lists, collection cells,
//! macros, and Focus Window live-window lists.

use crate::image_view::ImageViewTransform;
use crate::window_types::WindowInfo;
use sqyre_domain::{CellSelection, CoordinateRef, ItemSortBy, ItemSortThen};
use std::sync::mpsc::Receiver;

/// Fixed cell size (thumb + padding; no under-icon label).
pub(crate) const GRID_CELL: f32 = 64.0;
pub(crate) const GRID_THUMB: f32 = 52.0;
pub(crate) const GRID_GAP: f32 = crate::theme::DENSE_GAP;
/// Compact cells for Image Search tip edit.
/// Floor when many targets share a row; [`EDIT_CELL_MAX`] is used for few items.
pub(crate) const EDIT_CELL: f32 = 40.0;
pub(crate) const EDIT_THUMB: f32 = 36.0;
pub(crate) const EDIT_CELL_MAX: f32 = 112.0;
pub(crate) const EDIT_GAP: f32 = crate::theme::DENSE_GAP;
/// In-progress collection cell selection (1-based inclusive).
#[derive(Debug, Clone)]
pub struct CollectionCellPick {
    pub program: String,
    pub collection: String,
    pub rows: i32,
    pub cols: i32,
    /// Selected cells. Empty until the user clicks or drags.
    pub sel: CellSelection,
    /// In-progress drag. The base is the set from before this gesture.
    pub(crate) drag: Option<CellDrag>,
    pub(crate) view: ImageViewTransform,
}

/// Left-drag unions a rectangle onto [`CellDrag::base`]. Right-drag subtracts one.
#[derive(Debug, Clone)]
pub(crate) struct CellDrag {
    pub anchor: (i32, i32),
    pub base: CellSelection,
    pub add: bool,
}

impl CollectionCellPick {
    pub fn new(
        program: impl Into<String>,
        collection: impl Into<String>,
        rows: i32,
        cols: i32,
    ) -> Self {
        Self {
            program: program.into(),
            collection: collection.into(),
            rows: rows.max(1),
            cols: cols.max(1),
            sel: CellSelection::default(),
            drag: None,
            view: ImageViewTransform::default(),
        }
    }

    pub fn with_initial_sel(mut self, sel: Option<CellSelection>) -> Self {
        if let Some(sel) = sel {
            self.sel = sel;
        }
        self
    }

    pub fn reset_view(&mut self) {
        self.view.reset();
    }

    pub fn to_ref(&self) -> Option<CoordinateRef> {
        if self.sel.is_empty() {
            None
        } else {
            Some(CoordinateRef::collection_cells(
                &self.program,
                &self.collection,
                &self.sel,
            ))
        }
    }
}

/// Search order copied into the Pick items dialog so its summary matches the action.
#[derive(Debug, Clone)]
pub struct ItemsPickSort {
    pub sort_by: ItemSortBy,
    pub sort_then: ItemSortThen,
    pub tag_priority: Vec<String>,
}

/// Which modal picker is open from an action edit tip (or similar).
#[derive(Debug, Default)]
pub enum ActivePicker {
    #[default]
    None,
    /// Multi-select item targets (`program~item`).
    ///
    /// When `staged_tags` is `Some`, the picker also edits Image Search tag filters.
    Items {
        search: String,
        staged: Vec<String>,
        staged_tags: Option<Vec<String>>,
        /// Set with Image Search tag filters so the dialog summary uses search order.
        /// `None` for pickers that only choose explicit items (overlay gate).
        inclusion_sort: Option<ItemsPickSort>,
    },
    /// Point or search-area coordinate picker (`kind` selects catalog + result).
    Coord {
        kind: CoordKind,
        search: String,
        /// Working value shown/edited in the picker.
        value: String,
        /// When set, list is replaced by the collection cell grid.
        cell_pick: Option<CollectionCellPick>,
        /// Scroll selected row into view once on open.
        scroll_to_selection: bool,
    },
    Macro {
        search: String,
        value: String,
        scroll_to_selection: bool,
    },
    /// Live OS windows for Focus Window (`process_path` + `window_title`).
    Window {
        search: String,
        process_path: String,
        window_title: String,
        windows: Vec<WindowInfo>,
        load_error: Option<String>,
        scroll_to_selection: bool,
        /// Background `list_open_windows` result; polled each frame while open.
        pending: Option<Receiver<Result<Vec<WindowInfo>, super::FetchWindowsError>>>,
    },
}

impl Clone for ActivePicker {
    fn clone(&self) -> Self {
        match self {
            ActivePicker::None => ActivePicker::None,
            ActivePicker::Items {
                search,
                staged,
                staged_tags,
                inclusion_sort,
            } => ActivePicker::Items {
                search: search.clone(),
                staged: staged.clone(),
                staged_tags: staged_tags.clone(),
                inclusion_sort: inclusion_sort.clone(),
            },
            ActivePicker::Coord {
                kind,
                search,
                value,
                cell_pick,
                scroll_to_selection,
            } => ActivePicker::Coord {
                kind: *kind,
                search: search.clone(),
                value: value.clone(),
                cell_pick: cell_pick.clone(),
                scroll_to_selection: *scroll_to_selection,
            },
            ActivePicker::Macro {
                search,
                value,
                scroll_to_selection,
            } => ActivePicker::Macro {
                search: search.clone(),
                value: value.clone(),
                scroll_to_selection: *scroll_to_selection,
            },
            ActivePicker::Window {
                search,
                process_path,
                window_title,
                windows,
                load_error,
                scroll_to_selection,
                pending: _,
            } => ActivePicker::Window {
                search: search.clone(),
                process_path: process_path.clone(),
                window_title: window_title.clone(),
                windows: windows.clone(),
                load_error: load_error.clone(),
                scroll_to_selection: *scroll_to_selection,
                // In-flight loads are not cloned.
                pending: None,
            },
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum CoordKind {
    Point,
    SearchArea,
}

#[derive(Debug, Clone)]
pub enum PickerResult {
    None,
    /// Explicit item targets; `target_tags` is set when the Image Search filter
    /// editor was shown in the picker.
    Items {
        targets: Vec<String>,
        target_tags: Option<Vec<String>>,
    },
    Point(CoordinateRef),
    SearchArea(CoordinateRef),
    MacroName(String),
    Window {
        process_path: String,
        window_title: String,
    },
}

impl ActivePicker {
    pub fn is_open(&self) -> bool {
        !matches!(self, Self::None)
    }

    pub(crate) fn cell_pick_mut(&mut self) -> Option<&mut Option<CollectionCellPick>> {
        match self {
            Self::Coord { cell_pick, .. } => Some(cell_pick),
            _ => None,
        }
    }

    pub(crate) fn coord_kind(&self) -> Option<CoordKind> {
        match self {
            Self::Coord { kind, .. } => Some(*kind),
            _ => None,
        }
    }
}
