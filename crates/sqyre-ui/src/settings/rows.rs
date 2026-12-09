//! Settings declarations: one per section, group and row, beside the body
//! that paints them.
//!
//! [`settings_section!`] declares a section (title, keywords, build gate),
//! its groups (title, keywords, painter) and their rows (keywords, feature
//! gate) in one place, so a row the body paints is always one the nav search
//! knows about. [`SettingsUi`](super::SettingsUi) paints a section by walking
//! its groups: each shown group gets its title and its painter, which draws
//! through [`SettingsRows`] so rows the query or build rules out stay hidden.

use super::services::{PermissionsSection, SettingsFeatures, Updater};
use super::{Avail, SettingsUi};
use crate::text::Query;
use sqyre_domain::Macro;
use sqyre_persist::{Database, ProgramCatalog};

/// One searchable Settings row.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SettingRow {
    /// The row's visible label, for rows that are one labeled control
    /// ([`SettingsRows::checkbox`], [`SettingsRows::labeled`],
    /// [`SettingsRows::num_row`]); empty for rows that label their own parts.
    /// Search matches it like a keyword.
    pub(crate) label: &'static str,
    /// Hover text for [`Self::label`].
    pub(crate) help: Option<&'static str>,
    pub(crate) keywords: &'static [&'static str],
    /// Whether this build can show the row.
    pub(crate) gate: fn(SettingsFeatures) -> bool,
    /// Matches queries the keywords cannot list (labels from the domain).
    pub(crate) also: fn(Query<'_>) -> bool,
    /// Painted inside its group's collapsed Advanced block.
    pub(crate) advanced: bool,
}

impl SettingRow {
    /// The query names this row (its keywords; "advanced" for an Advanced knob).
    fn named_by(&self, q: Query<'_>) -> bool {
        q.matches_any(self.keywords)
            || (!self.label.is_empty() && q.matches(self.label))
            || (self.advanced && q.matches("advanced"))
    }

    fn matches(&self, q: Query<'_>) -> bool {
        self.named_by(q) || (self.also)(q)
    }
}

/// Paints one group's rows.
pub(crate) type PaintGroup = fn(&mut SettingsUi, &mut SectionCx<'_, '_>);

/// Rows under one title; a query naming the group reveals all of them.
#[derive(Clone, Copy)]
pub(crate) struct SettingGroup {
    /// Sub-header above the rows; empty for a section's untitled lead group.
    pub(crate) title: &'static str,
    pub(crate) keywords: &'static [&'static str],
    pub(crate) rows: &'static [SettingRow],
    pub(crate) paint: PaintGroup,
}

impl SettingGroup {
    fn named_by(&self, q: Query<'_>) -> bool {
        q.matches_any(self.keywords) || (!self.title.is_empty() && q.matches(self.title))
    }
}

/// A Settings section: its nav label, keywords, and groups in paint order.
#[derive(Clone, Copy)]
pub(crate) struct SettingSection {
    pub(crate) label: &'static str,
    pub(crate) keywords: &'static [&'static str],
    /// Whether this build and shell offer the section.
    pub(crate) avail: fn(Avail) -> bool,
    pub(crate) groups: &'static [SettingGroup],
}

impl SettingSection {
    #[cfg(test)]
    pub(crate) fn rows(&self) -> impl Iterator<Item = &'static SettingRow> {
        self.groups.iter().flat_map(|g| g.rows.iter())
    }

    fn named_by(&self, q: Query<'_>) -> bool {
        q.matches_any(self.keywords) || q.matches(self.label)
    }

    /// The nav shows this section for `q`: the build offers it, and the
    /// section, a group, or a row this build offers matches.
    pub(crate) fn visible(&self, q: Query<'_>, avail: Avail) -> bool {
        (self.avail)(avail)
            && (q.is_empty()
                || self.named_by(q)
                || self.groups.iter().any(|g| {
                    let offered = g.rows.iter().filter(|r| (r.gate)(avail.features));
                    let mut offered = offered.peekable();
                    offered.peek().is_some() && (g.named_by(q) || offered.any(|r| r.matches(q)))
                }))
    }
}

/// What a group painter draws with: the body `Ui`, the row filter, and the
/// workspace data and shell services the page was handed.
pub(crate) struct SectionCx<'a, 'q> {
    pub(crate) ui: &'a mut egui::Ui,
    pub(crate) rows: &'a mut SettingsRows<'q>,
    pub(crate) db: &'a mut Database,
    pub(crate) macros: &'a mut Vec<Macro>,
    pub(crate) catalog: &'a mut ProgramCatalog,
    pub(crate) updater: &'a mut dyn Updater,
    pub(crate) macro_hotkeys: &'a sqyre_hotkeys::MacroHotkeyBridge,
    pub(crate) permissions: Option<&'a mut dyn PermissionsSection>,
}

/// Declares a section with its groups and rows:
///
/// ```ignore
/// settings_section! {
///     SECTION "Label" ["section", "keywords"] if avail_fn {
///         GROUP "Title" ["group keywords"] => SettingsUi::paint_group {
///             ROW ["row", "keywords"],
///             GATED ["…"] if |f| f.autostart,
///             EXTRA ["…"] also extra_match_fn,
///             #[advanced] KNOB ["…"],
///         }
///     }
/// }
/// ```
///
/// The section gate (`if avail_fn`) and row `#[advanced]` / `also` / `if`
/// parts are optional. A group titled `""` paints no sub-header; its painter
/// paints `#[advanced]` rows inside [`SettingsRows::advanced`].
macro_rules! settings_section {
    ($section:ident $label:literal [$($skw:expr),* $(,)?] $(if $avail:path)? {
        $( $group:ident $title:literal [$($gkw:expr),* $(,)?] => $paint:path {
            $( $(#[$adv:ident])? $row:ident $($row_label:literal $(help $help:path)?)? [$($kw:expr),* $(,)?] $(also $also:ident)? $(if $gate:expr)? , )*
        } )*
    }) => {
        $(
            $(
                pub(crate) const $row: $crate::settings::rows::SettingRow =
                    $crate::settings::rows::SettingRow {
                        label: settings_section!(@label $($row_label)?),
                        help: settings_section!(@help $($($help)?)?),
                        keywords: &[$($kw),*],
                        gate: settings_section!(@gate $($gate)?),
                        also: settings_section!(@also $($also)?),
                        advanced: settings_section!(@advanced $($adv)?),
                    };
            )*
            pub(crate) const $group: $crate::settings::rows::SettingGroup =
                $crate::settings::rows::SettingGroup {
                    title: $title,
                    keywords: &[$($gkw),*],
                    rows: &[$($row),*],
                    paint: $paint,
                };
        )*
        pub(crate) const $section: $crate::settings::rows::SettingSection =
            $crate::settings::rows::SettingSection {
                label: $label,
                keywords: &[$($skw),*],
                avail: settings_section!(@avail $($avail)?),
                groups: &[$($group),*],
            };
    };
    (@label) => { "" };
    (@label $label:literal) => { $label };
    (@help) => { None };
    (@help $help:path) => { Some($help) };
    (@gate) => { |_| true };
    (@gate $gate:expr) => { $gate };
    (@also) => { |_| false };
    (@also $also:ident) => { $also };
    (@advanced) => { false };
    (@advanced advanced) => { true };
    (@avail) => { |_| true };
    (@avail $avail:path) => { $avail };
}
pub(crate) use settings_section;

/// Paints one section's rows for the current query and build.
pub(crate) struct SettingsRows<'q> {
    q: Query<'q>,
    /// The group being painted ([`Self::enter_group`]).
    group: Option<&'static SettingGroup>,
    /// The query names the section.
    section_hit: bool,
    /// The query names the section or the current group.
    hit: bool,
    features: SettingsFeatures,
    dirty: bool,
    /// Rows shown this paint (coverage tests).
    #[cfg(test)]
    pub(crate) shown: Vec<&'static [&'static str]>,
}

impl<'q> SettingsRows<'q> {
    pub(crate) fn new(q: Query<'q>, section: &SettingSection, features: SettingsFeatures) -> Self {
        Self {
            q,
            group: None,
            section_hit: section.named_by(q),
            hit: section.named_by(q),
            features,
            dirty: false,
            #[cfg(test)]
            shown: Vec::new(),
        }
    }

    pub(crate) fn query(&self) -> Query<'q> {
        self.q
    }

    pub(crate) fn features(&self) -> SettingsFeatures {
        self.features
    }

    /// Whether `row` shows for this query and build (no side effects).
    pub(crate) fn visible(&self, row: &SettingRow) -> bool {
        self.revealed(row) || ((row.gate)(self.features) && (row.also)(self.q))
    }

    /// Whether `row` shows through its keywords, its group, or its section,
    /// leaving out its `also` match (a row that lists matches by name).
    pub(crate) fn revealed(&self, row: &SettingRow) -> bool {
        (row.gate)(self.features) && (self.q.is_empty() || self.hit || row.named_by(self.q))
    }

    /// Whether to paint `row`; the caller paints it when true.
    pub(crate) fn shows(&mut self, row: &SettingRow) -> bool {
        let visible = self.visible(row);
        #[cfg(test)]
        if visible {
            self.shown.push(row.keywords);
        }
        visible
    }

    /// `row`'s on/off control, labeled from the row, painted when `row`
    /// shows. True when toggled.
    pub(crate) fn checkbox(
        &mut self,
        ui: &mut egui::Ui,
        row: &SettingRow,
        value: &mut bool,
    ) -> bool {
        self.shows(row) && self.check(ui, value, row.label, row.help.unwrap_or_default())
    }

    /// An on/off control inside a row the caller already showed. True when
    /// toggled.
    pub(crate) fn check(
        &mut self,
        ui: &mut egui::Ui,
        value: &mut bool,
        label: &str,
        tip: &str,
    ) -> bool {
        let changed = ui
            .add(crate::widgets::Checkbox::new(value, label).tip(tip))
            .changed();
        self.dirty |= changed;
        changed
    }

    /// A numeric entry for `value`. True when it changed.
    pub(crate) fn num<Num: egui::emath::Numeric>(
        &mut self,
        ui: &mut egui::Ui,
        value: &mut Num,
        tip: &str,
        configure: impl FnOnce(crate::widgets::NumEntry<'_, Num>) -> crate::widgets::NumEntry<'_, Num>,
    ) -> bool {
        let mut v = *value;
        let changed = ui
            .add(configure(crate::widgets::num_entry(&mut v)).tip(tip))
            .changed();
        if changed {
            *value = v;
        }
        self.dirty |= changed;
        changed
    }

    /// [`Self::num`] followed by a Reset that restores `default`. True when
    /// either changed `value`.
    pub(crate) fn num_reset<Num: egui::emath::Numeric>(
        &mut self,
        ui: &mut egui::Ui,
        value: &mut Num,
        default: Num,
        tip: &str,
        configure: impl FnOnce(crate::widgets::NumEntry<'_, Num>) -> crate::widgets::NumEntry<'_, Num>,
    ) -> bool {
        let mut changed = self.num(ui, value, tip, configure);
        if super::common::settings_reset_btn(ui, "Reset to default").clicked() {
            *value = default;
            self.dirty = true;
            changed = true;
        }
        changed
    }

    /// `label` then [`Self::num`] on one line. True when `value` changed.
    pub(crate) fn labeled_num<Num: egui::emath::Numeric>(
        &mut self,
        ui: &mut egui::Ui,
        value: &mut Num,
        label: &str,
        tip: &str,
        configure: impl FnOnce(crate::widgets::NumEntry<'_, Num>) -> crate::widgets::NumEntry<'_, Num>,
    ) -> bool {
        ui.horizontal(|ui| {
            ui.label(label);
            self.num(ui, value, tip, configure)
        })
        .inner
    }

    /// `row`'s label followed by its controls on one line, painted when `row`
    /// shows. The row's help is the label's hover text, for rows whose
    /// controls do not explain the setting on their own.
    pub(crate) fn labeled(
        &mut self,
        ui: &mut egui::Ui,
        row: &SettingRow,
        paint: impl FnOnce(&mut egui::Ui, &mut Self),
    ) {
        if !self.shows(row) {
            return;
        }
        ui.horizontal(|ui| {
            let label = ui.label(row.label);
            if let Some(tip) = row.help {
                label.on_hover_text(tip);
            }
            paint(ui, self);
        });
    }

    /// `row`'s label then a numeric entry (hover text from the row's help),
    /// painted when `row` shows. True when `value` changed.
    pub(crate) fn num_row<Num: egui::emath::Numeric>(
        &mut self,
        ui: &mut egui::Ui,
        row: &SettingRow,
        value: &mut Num,
        configure: impl FnOnce(crate::widgets::NumEntry<'_, Num>) -> crate::widgets::NumEntry<'_, Num>,
    ) -> bool {
        self.shows(row)
            && self.labeled_num(
                ui,
                value,
                row.label,
                row.help.unwrap_or_default(),
                configure,
            )
    }

    /// A value changed outside the helpers above (combo, color, button).
    pub(crate) fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// A value changed this paint; the caller persists.
    pub(crate) fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Start painting `group`: a query naming the group reveals every row in
    /// it. Whether any of its rows shows (the group paints only then).
    pub(crate) fn enter_group(&mut self, group: &'static SettingGroup) -> bool {
        self.group = Some(group);
        self.hit = self.section_hit || group.named_by(self.q);
        group.rows.iter().any(|r| self.visible(r))
    }

    /// The current group's collapsed "Advanced" block, holding its
    /// `#[advanced]` rows: shown when any of them shows, and forced open
    /// while the query names one.
    pub(crate) fn advanced(
        &mut self,
        ui: &mut egui::Ui,
        paint: impl FnOnce(&mut egui::Ui, &mut Self),
    ) {
        let group = self.group.expect("advanced() paints inside a group");
        let mut any = false;
        for knob in group.rows.iter().filter(|r| r.advanced) {
            // A collapsed body paints nothing; the block still offers the knob.
            any |= self.shows(knob);
        }
        if !any {
            return;
        }
        let force_open =
            !self.q.is_empty() && group.rows.iter().any(|r| r.advanced && r.named_by(self.q));
        crate::layout::Disclosure::advanced(("settings_advanced", group.title))
            .force_open(force_open)
            .show(ui, |ui| paint(ui, self));
    }
}
