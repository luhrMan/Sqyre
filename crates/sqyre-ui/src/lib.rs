#![forbid(unsafe_code)]

//! The renderer (I15–I19): one generic walk over the app's root value,
//! four egui surfaces, leaf widgets private to `widgets/`, and the
//! eframe shell glue. With the overlay it is one of only two egui
//! crates.

// The `View` derive's generated code names `::sqyre_ui`; inside
// this crate that path needs the self-alias (as in sqyre-domain).
#[cfg(test)]
extern crate self as sqyre_ui;

pub(crate) mod layout;
pub(crate) mod surface;
pub(crate) mod widgets;

mod autostart;
#[cfg(target_os = "linux")]
mod desktop_entry;
mod emoji;
mod env;
mod intent;
mod jobs;
mod path;
mod problem;
mod repaint;
mod shell;
mod view;
mod walk;
mod window_frame;

#[cfg(any(test, feature = "test-support"))]
pub mod test;

pub use autostart::set_autostart;
pub use emoji::EmojiFont;
pub use intent::{Command, HistoryStep, Intent, NewEntity, Place, Room};
pub use jobs::{JobId, Jobs};
pub use path::{Path, Segment};
pub use problem::{Problem, ProblemMark, Problems, Severity, PASSING_FOR};
pub use repaint::Repaint;
#[cfg(target_os = "android")]
pub use shell::run_android;
pub use shell::{run, CoveredEdges, RunError, ShellOptions};
pub use view::{
    toggle_right_panel, App, BarIcon, ClipboardPress, Frame, FrameCx, IconView, KeyPresses,
    LibraryCx, Making, PaletteOutcome, PaletteRowView, PanelOpening, RefOption, RefOptions,
    RowOutcome, RowPicture, RunningProgramOutcome, ShowCx, SideView, StripPicture, Submenu,
    TargetTint, View, WindowPickerRow, WindowPickerView, ZoomPress,
};
pub use walk::{FieldNames, FormPart, PICKS_OVER_OTHER_APPS};
pub use widgets::action_types::ActionTypeRow;
pub use widgets::coord::{
    AreaGeometry, CoordGeometries, MonitorLook, MonitorPicture, PointEditor, PointGeometry,
    RecordedOn, SearchAreaEditor,
};
pub use widgets::described::DescribedOption;
pub use widgets::icon::{glyph, ActionIconSpec};
pub use widgets::icon_grid::{images_or_icon, ItemVariants, TargetCell, TargetGroup};
pub use widgets::image_view::{ImageKind, ImageView, ImageViewState};
pub use widgets::list::{
    name_matches, text_matches, GroupSwitch, GroupedListOutcome, GroupedListRow, GroupedMenu,
    HotkeyMark, RowRename, RowRenameEvent,
};
pub use widgets::mask::{MaskEditor, MaskScrimState};
pub use widgets::match_check::{HeatmapStampMap, MatchCheckState, MatchCheckView, Scoring};
pub use widgets::path_picture::{path_canvas, path_words};
pub use widgets::place_tip::PlaceRef;
pub use widgets::title::{TitleOutcome, TitlePart};
pub use widgets::tree::{
    RowTip, TipSection, TreeCommands, TreeMenuPick, TreeMove, TreeNode, TreeOutcome, TreeRow,
};
pub use widgets::ButtonKind;

/// `#[derive(View)]` for view-state types; see the derive's docs.
pub use sqyre_fields_derive::View;

/// Support paths for `#[derive(View)]`'s generated code. Only the
/// derive names them.
#[doc(hidden)]
pub mod __private {
    pub use crate::intent::Room;
    pub use crate::path::Segment;
    pub use crate::view::{ShowCx, View};
}
