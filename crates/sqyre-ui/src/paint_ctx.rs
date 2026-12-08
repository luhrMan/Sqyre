//! Shared borrow bundles for UI painters (avoids long argument lists).

use crate::icons::cache::IconCache;
use crate::preview_tooltip::PreviewTooltipCache;
use crate::record::chord::ChordRecordUi;
use crate::vars::VarTheme;
use sqyre_domain::ActionId;
use sqyre_hotkeys::{MacroHotkeyBridge, ScreenClickBridge};
use sqyre_persist::CatalogView;
use sqyre_ports::HighlightSnapshot;
use std::collections::HashMap;

pub struct CatalogPaint<'a> {
    pub catalog: CatalogView<'a>,
    pub icons: &'a mut IconCache,
    pub previews: &'a mut PreviewTooltipCache,
}

/// Catalog + icon cache + var theme: what a summary-pill cell or tree row
/// needs to paint its leading icon and pills.
pub(crate) struct PillPaint<'a> {
    pub catalog: CatalogView<'a>,
    pub icons: &'a mut IconCache,
    pub theme: VarTheme<'a>,
}

pub struct RecordBridges<'a> {
    pub chord_record: &'a mut ChordRecordUi,
    pub macro_hotkeys: &'a MacroHotkeyBridge,
    pub screen_click: &'a ScreenClickBridge,
}

pub(crate) struct TreePaint<'a> {
    pub catalog: CatalogView<'a>,
    pub icons: &'a mut IconCache,
    pub theme: VarTheme<'a>,
    pub(crate) active_macro: &'a sqyre_domain::Macro,
    pub macro_name: &'a str,
    pub hl_snap: &'a HighlightSnapshot,
    /// Currently selected tree nodes (action or Else folder sentinels).
    pub selected: &'a [ActionId],
    /// Primary selected action when it is a real node (not an Else folder sentinel).
    pub(crate) selected_action: Option<&'a sqyre_domain::Action>,
    /// Per-frame summary-pill cache (keyed by action id; filled on demand).
    pub(crate) pills_cache: &'a mut HashMap<ActionId, (u64, Vec<crate::model::SummaryPill>)>,
    pub(crate) paint_revision: u64,
    /// Show per-row Logs buttons (user "Log Meta Images" setting).
    pub show_logs: bool,
    /// Row being swiped (or settling) and its horizontal offset.
    pub swipe: Option<(ActionId, f32)>,
}

/// Var-pill theme plus the macro whose variables are in scope: what every
/// validated field editor needs to paint pills and check references.
#[derive(Clone, Copy)]
pub(crate) struct VarScope<'a> {
    pub theme: VarTheme<'a>,
    pub(crate) active_macro: Option<&'a sqyre_domain::Macro>,
}

/// Catalog paint + var theme + recording bridges (action tooltip / defaults edit).
pub struct TipUiCtx<'a> {
    pub paint: CatalogPaint<'a>,
    pub theme: VarTheme<'a>,
    pub bridges: RecordBridges<'a>,
}

/// Bundled args for [`crate::action_tooltip::edit::paint_edit_fields`].
pub(crate) struct EditFieldsCtx<'a> {
    pub paint: CatalogPaint<'a>,
    pub bridges: RecordBridges<'a>,
    pub vars: VarScope<'a>,
    pub macros: &'a [(String, Vec<String>)],
}

impl<'a> EditFieldsCtx<'a> {
    /// Reborrow an edit tip's context for its fields; `active_macro` scopes
    /// variable suggestions (`None` for action defaults).
    pub(crate) fn from_tip(
        tip: &'a mut TipUiCtx<'_>,
        active_macro: Option<&'a sqyre_domain::Macro>,
        macros: &'a [(String, Vec<String>)],
    ) -> Self {
        Self {
            paint: CatalogPaint {
                catalog: tip.paint.catalog,
                icons: tip.paint.icons,
                previews: tip.paint.previews,
            },
            bridges: RecordBridges {
                chord_record: tip.bridges.chord_record,
                macro_hotkeys: tip.bridges.macro_hotkeys,
                screen_click: tip.bridges.screen_click,
            },
            vars: VarScope {
                theme: tip.theme,
                active_macro,
            },
            macros,
        }
    }
}
