//! Settings rows: one declaration per row drives section search, row
//! visibility, feature gating, and dirty tracking.
//!
//! [`settings_section!`] declares a section's rows (keywords + optional
//! feature gate) and the section table in one place, so a row the body paints
//! is always one the nav search knows about. The body paints through
//! [`SettingsRows`], which hides rows the query or build rules out and
//! collects whether any control changed.

use super::services::SettingsFeatures;

/// One searchable Settings row.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SettingRow {
    pub(crate) keywords: &'static [&'static str],
    /// Whether this build can show the row.
    pub(crate) gate: fn(SettingsFeatures) -> bool,
}

/// Rows under one heading; a query naming the group reveals all of them.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SettingGroup {
    pub(crate) keywords: &'static [&'static str],
    pub(crate) rows: &'static [SettingRow],
}

/// A Settings section's own keywords and its row groups.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SettingSection {
    pub(crate) keywords: &'static [&'static str],
    pub(crate) groups: &'static [SettingGroup],
}

impl SettingSection {
    #[cfg(test)]
    pub(crate) fn rows(&self) -> impl Iterator<Item = &'static SettingRow> {
        self.groups.iter().flat_map(|g| g.rows.iter())
    }

    /// The nav shows this section for `q`: the section, a group, or a row
    /// this build offers matches.
    pub(crate) fn matches(&self, q: &str, features: SettingsFeatures) -> bool {
        q.is_empty()
            || query_matches(q, self.keywords)
            || self.groups.iter().any(|g| {
                let offered = g.rows.iter().filter(|r| (r.gate)(features));
                let mut offered = offered.peekable();
                offered.peek().is_some()
                    && (query_matches(q, g.keywords)
                        || offered.any(|r| query_matches(q, r.keywords)))
            })
    }
}

/// Declares a section's rows, groups, and section table:
///
/// ```ignore
/// settings_section! {
///     SECTION ["section", "keywords"] {
///         GROUP ["group keywords"] {
///             ROW ["row", "keywords"],
///             GATED ["…"] if |f| f.autostart,
///         }
///     }
/// }
/// ```
macro_rules! settings_section {
    ($section:ident [$($skw:expr),* $(,)?] {
        $( $group:ident [$($gkw:expr),* $(,)?] {
            $( $row:ident [$($kw:expr),* $(,)?] $(if $gate:expr)? , )*
        } )*
    }) => {
        $(
            $(
                pub(crate) const $row: $crate::settings::rows::SettingRow =
                    $crate::settings::rows::SettingRow {
                        keywords: &[$($kw),*],
                        gate: settings_section!(@gate $($gate)?),
                    };
            )*
            pub(crate) const $group: $crate::settings::rows::SettingGroup =
                $crate::settings::rows::SettingGroup {
                    keywords: &[$($gkw),*],
                    rows: &[$($row),*],
                };
        )*
        pub(crate) const $section: $crate::settings::rows::SettingSection =
            $crate::settings::rows::SettingSection {
                keywords: &[$($skw),*],
                groups: &[$($group),*],
            };
    };
    (@gate) => { |_| true };
    (@gate $gate:expr) => { $gate };
}
pub(crate) use settings_section;

pub(crate) fn query_matches(q: &str, keywords: &[&str]) -> bool {
    keywords.iter().any(|k| crate::text::fuzzy_match_fold(q, k))
}

/// Paints one section's rows for the current query and build.
pub(crate) struct SettingsRows<'q> {
    q: &'q str,
    /// The query names the section or the current group.
    hit: bool,
    features: SettingsFeatures,
    dirty: bool,
    /// Rows shown this paint (coverage tests).
    #[cfg(test)]
    pub(crate) shown: Vec<&'static [&'static str]>,
}

impl<'q> SettingsRows<'q> {
    pub(crate) fn new(q: &'q str, section: &SettingSection, features: SettingsFeatures) -> Self {
        Self {
            q,
            hit: query_matches(q, section.keywords),
            features,
            dirty: false,
            #[cfg(test)]
            shown: Vec::new(),
        }
    }

    pub(crate) fn query(&self) -> &'q str {
        self.q
    }

    pub(crate) fn features(&self) -> SettingsFeatures {
        self.features
    }

    /// Whether `row` shows for this query and build (no side effects).
    pub(crate) fn visible(&self, row: &SettingRow) -> bool {
        (row.gate)(self.features)
            && (self.q.is_empty() || self.hit || query_matches(self.q, row.keywords))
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

    /// Paint `row` when it shows; `paint` returns whether a value changed.
    pub(crate) fn row(&mut self, row: &SettingRow, paint: impl FnOnce() -> bool) {
        if self.shows(row) && paint() {
            self.dirty = true;
        }
    }

    /// A labeled on/off row.
    pub(crate) fn checkbox(
        &mut self,
        ui: &mut egui::Ui,
        row: &SettingRow,
        value: &mut bool,
        label: &str,
        tip: &str,
    ) -> bool {
        let mut changed = false;
        self.row(row, || {
            changed = ui
                .add(crate::widgets::Checkbox::new(value, label).tip(tip))
                .changed();
            changed
        });
        changed
    }

    /// A `label` followed by its controls on one line, painted when `row`
    /// shows. `label_tip` is the label's hover text, for rows whose controls
    /// do not explain the setting on their own.
    pub(crate) fn labeled(
        &mut self,
        ui: &mut egui::Ui,
        row: &SettingRow,
        label: &str,
        label_tip: Option<&str>,
        paint: impl FnOnce(&mut egui::Ui, &mut Self),
    ) {
        if !self.shows(row) {
            return;
        }
        ui.horizontal(|ui| {
            let label = ui.label(label);
            if let Some(tip) = label_tip {
                label.on_hover_text(tip);
            }
            paint(ui, self);
        });
    }

    pub(crate) fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    /// A value changed this paint; the caller persists.
    pub(crate) fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Paint `group` when any of its rows shows; a query naming the group
    /// reveals every row in it.
    pub(crate) fn group(&mut self, group: &SettingGroup, paint: impl FnOnce(&mut Self)) {
        let hit = self.hit || query_matches(self.q, group.keywords);
        let outer = std::mem::replace(&mut self.hit, hit);
        if group.rows.iter().any(|r| self.visible(r)) {
            paint(self);
        }
        self.hit = outer;
    }

    /// Collapsed "Advanced" block holding `knobs`, shown when any knob shows
    /// and forced open while the query names one.
    pub(crate) fn advanced(
        &mut self,
        ui: &mut egui::Ui,
        id_salt: &str,
        knobs: &[&SettingRow],
        paint: impl FnOnce(&mut egui::Ui, &mut Self),
    ) {
        let mut any = false;
        for knob in knobs {
            // A collapsed body paints nothing; the block still offers the knob.
            any |= self.shows(knob);
        }
        if !any {
            return;
        }
        let force_open =
            !self.q.is_empty() && knobs.iter().any(|k| query_matches(self.q, k.keywords));
        crate::layout::collapsible_header("Advanced", id_salt)
            .open(force_open.then_some(true))
            .show(ui, |ui| paint(ui, self));
    }
}
