//! Sections: the one way a panel, page, or tip titles, frames, and folds a
//! block of content.
//!
//! **Cards.** [`card`] frames full-width content; [`wrapped_card`] frames
//! compact fields that flow left to right and wrap; [`card_frame`] is the
//! frame itself for callers that restyle it (selection stroke, list items).
//!
//! **Disclosures.** [`Disclosure`] folds secondary or expert options away,
//! collapsed by default; [`collapsing_state`] serves headers that paint
//! their own row.
//!
//! **Headers.**
//! Two levels, both bold: [`Section::new`] at body size titles a section of a
//! panel or page; [`Section::sub`] at small size titles a group inside one.
//! A section header draws a separator above itself when something precedes it
//! in the same `Ui`, so separators follow from the layout and call sites never
//! place one next to a header.

use egui;

/// The `(n)` count string [`count_suffix`] paints — also for width pre-measure.
pub(crate) fn count_text(count: usize) -> String {
    format!("({count})")
}

/// Weak `(count)` label.
pub(crate) fn count_suffix(ui: &mut egui::Ui, count: usize) -> egui::Response {
    ui.weak(count_text(count))
}

/// Header level: what a header titles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Level {
    /// A section of a panel or page: body-size bold, separator above when preceded.
    Section,
    /// A group inside a section: small bold, no separator.
    Sub,
}

/// Header row for a block of content: bold title, optional hover help, an
/// optional weak `(count)` after the title, and optional actions on the right.
///
/// Actions stay on the title row while they fit and drop to a right-aligned
/// row of their own when the pane is too narrow.
#[must_use = "call `header` or `header_with` to paint it"]
pub(crate) struct Section<'a> {
    title: &'a str,
    level: Level,
    count: Option<usize>,
    tip: &'a str,
}

impl<'a> Section<'a> {
    /// Title of a section of a panel or page.
    pub(crate) fn new(title: &'a str) -> Self {
        Self {
            title,
            level: Level::Section,
            count: None,
            tip: "",
        }
    }

    /// Title of a group inside a section.
    pub(crate) fn sub(title: &'a str) -> Self {
        Self {
            level: Level::Sub,
            ..Self::new(title)
        }
    }

    /// Show a weak `(count)` after the title.
    pub(crate) fn count(mut self, count: usize) -> Self {
        self.count = Some(count);
        self
    }

    /// Hover help on the title; empty means none.
    pub(crate) fn tip(mut self, help: &'a str) -> Self {
        self.tip = help;
        self
    }

    /// Paint the header without actions; returns the title response.
    pub(crate) fn header(self, ui: &mut egui::Ui) -> egui::Response {
        self.paint(ui, None::<fn(&mut egui::Ui)>)
    }

    /// Paint the header with `actions` laid out right to left at its right edge
    /// (the first widget added is rightmost); returns the title response.
    pub(crate) fn header_with(
        self,
        ui: &mut egui::Ui,
        actions: impl FnOnce(&mut egui::Ui),
    ) -> egui::Response {
        self.paint(ui, Some(actions))
    }

    fn rich_title(&self) -> egui::RichText {
        match self.level {
            Level::Section => egui::RichText::new(self.title).strong(),
            Level::Sub => crate::text::caption_heading(self.title),
        }
    }

    fn title_style(&self) -> egui::TextStyle {
        match self.level {
            Level::Section => egui::TextStyle::Body,
            Level::Sub => egui::TextStyle::Small,
        }
    }

    fn paint(
        self,
        ui: &mut egui::Ui,
        actions: Option<impl FnOnce(&mut egui::Ui)>,
    ) -> egui::Response {
        if self.level == Level::Section && preceded(ui) {
            super::section_separator(ui);
        }
        let Some(actions) = actions else {
            return ui.horizontal(|ui| self.title_and_count(ui)).inner;
        };

        // Actions width is remembered from last frame: the title row must know
        // whether they fit before it paints them.
        let width_id = ui.id().with(("section_actions_w", self.title));
        let actions_w: f32 = ui.ctx().data(|d| d.get_temp(width_id)).unwrap_or(0.0);
        let gap = ui.spacing().item_spacing.x;
        let mut need =
            crate::text::text_width(ui, self.title, self.title_style()) + gap + actions_w;
        if let Some(n) = self.count {
            need += crate::text::text_width(ui, &count_text(n), egui::TextStyle::Body) + gap;
        }
        let fits = need <= super::visible_width(ui);

        let mut measured = 0.0;
        let measure = |row: &mut egui::Ui| {
            actions(row);
            measured = row.min_rect().width();
        };
        let title = if fits {
            ui.with_layout(egui::Layout::top_down_justified(egui::Align::LEFT), |ui| {
                super::clamp_row_right_to_clip(ui);
                ui.horizontal(|ui| {
                    let title = self.title_and_count(ui);
                    crate::widgets::right_button_row(ui, measure);
                    title
                })
                .inner
            })
            .inner
        } else {
            let title = ui.horizontal(|ui| self.title_and_count(ui)).inner;
            crate::widgets::right_button_row(ui, measure);
            title
        };
        if (measured - actions_w).abs() > 0.5 {
            ui.ctx().data_mut(|d| d.insert_temp(width_id, measured));
            ui.ctx().request_repaint();
        }
        title
    }

    fn title_and_count(&self, ui: &mut egui::Ui) -> egui::Response {
        let title = ui.add(egui::Label::new(self.rich_title()).selectable(false));
        let title = crate::help::tip(title, self.tip);
        if let Some(n) = self.count {
            count_suffix(ui, n);
        }
        title
    }
}

/// The card frame: `accent-wash` fill, `accent-selected` hairline, `radius-sm`.
pub(crate) fn card_frame(ui: &egui::Ui) -> egui::Frame {
    let t = crate::theme::tokens();
    egui::Frame::group(ui.style())
        .fill(t.accent_wash)
        .stroke(t.frame_stroke())
        .corner_radius(egui::CornerRadius::same(crate::theme::RADIUS_SM))
}

/// Full-width framed card for multi-line editors, grids, previews and lists.
pub(crate) fn card(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    // Cap width *inside* the frame. Measuring outside and then applying
    // `set_max_width` ignores inner_margin/stroke, so the right border clips.
    // Clip-anchored: the reserved scrollbar lane insets the clip, not max_rect.
    card_frame(ui).show(ui, |ui| {
        super::clamp_row_right_to_clip(ui);
        add_contents(ui);
    });
}

/// [`card`] whose children flow left to right and wrap: compact fields
/// (pills, checkboxes, numbers, short labeled edits), each label + control
/// one [`super::wrap_unit`].
pub(crate) fn wrapped_card(ui: &mut egui::Ui, add_contents: impl FnOnce(&mut egui::Ui)) {
    card(ui, |ui| {
        super::wrapped_row(ui, add_contents);
    });
}

/// Load a collapsing section and open it when `force_open` (scroll-to a hidden child).
///
/// Returns the state so the caller can `show_header` / `body` without building both
/// closures in one call — header and body often share a mutable icon cache.
pub(crate) fn collapsing_state(
    ui: &egui::Ui,
    id: egui::Id,
    force_open: bool,
) -> egui::collapsing_header::CollapsingState {
    let mut state =
        egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, false);
    if force_open && !state.is_open() {
        state.set_open(true);
        state.store(ui.ctx());
    }
    state
}

/// Collapsed-by-default disclosure: the one shared chrome for hiding
/// secondary or expert options, so every surface looks and behaves alike.
///
/// [`Disclosure::advanced`] is the standard expert bucket; [`Disclosure::new`]
/// names a whole optional group ("Appearance", …). `id_salt` keeps the open
/// state stable per call site.
#[must_use = "call `show` to paint it"]
pub(crate) struct Disclosure<'a, S: egui::AsIdSalt> {
    title: &'a str,
    id_salt: S,
    force_open: bool,
    snap: bool,
}

impl<'a, S: egui::AsIdSalt> Disclosure<'a, S> {
    pub(crate) fn new(title: &'a str, id_salt: S) -> Self {
        Self {
            title,
            id_salt,
            force_open: false,
            snap: false,
        }
    }

    /// Hold it open while `open` (a search names a knob inside, the value
    /// it hides is in use).
    pub(crate) fn force_open(mut self, open: bool) -> Self {
        self.force_open = open;
        self
    }

    /// Open and close without the tween, so a window fitting its height to
    /// its content sees the final body height on the next frame.
    pub(crate) fn snap(mut self) -> Self {
        self.snap = true;
        self
    }

    pub(crate) fn show<R>(
        self,
        ui: &mut egui::Ui,
        add_contents: impl FnOnce(&mut egui::Ui) -> R,
    ) -> egui::CollapsingResponse<R> {
        // The id `CollapsingHeader` derives from `id_salt`.
        let id = ui.make_persistent_id(&self.id_salt);
        let response = egui::CollapsingHeader::new(self.title)
            .default_open(false)
            .id_salt(self.id_salt)
            .open(self.force_open.then_some(true))
            .show(ui, add_contents);
        // `changed` is set when the open state toggles (click or `.open(…)`).
        if self.snap && response.header_response.changed() {
            let open = egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                id,
                false,
            )
            .is_open();
            let _ = ui.ctx().animate_bool_with_time(id, open, 0.0);
        }
        response
    }
}

impl<S: egui::AsIdSalt> Disclosure<'static, S> {
    /// The standard "Advanced" group: every form, tip and settings group puts
    /// its expert fields behind this.
    pub(crate) fn advanced(id_salt: S) -> Self {
        Self::new("Advanced", id_salt)
    }
}

/// Whether anything was already laid out in `ui` above the cursor.
fn preceded(ui: &egui::Ui) -> bool {
    ui.cursor().min.y > ui.max_rect().min.y + 0.5
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::test_util::{input, paint, screen};

    fn separator_count(shapes: &[egui::epaint::ClippedShape]) -> usize {
        shapes
            .iter()
            .filter(|s| matches!(s.shape, egui::Shape::LineSegment { .. }))
            .count()
    }

    fn painted(add: impl FnMut(&mut egui::Ui)) -> Vec<egui::epaint::ClippedShape> {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut add = add;
        paint(&ctx, input(screen(400.0, 300.0)), &mut add)
    }

    #[test]
    fn card_frame_uses_wash_fill_and_frame_stroke() {
        let ctx = egui::Context::default();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let f = card_frame(ui);
            let t = crate::theme::tokens();
            assert_eq!(f.fill, t.accent_wash);
            assert_eq!(f.stroke, t.frame_stroke());
            assert_eq!(
                f.corner_radius,
                egui::CornerRadius::same(crate::theme::RADIUS_SM)
            );
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn first_section_has_no_separator() {
        let shapes = painted(|ui| {
            Section::new("First").header(ui);
            ui.label("body");
        });
        assert_eq!(separator_count(&shapes), 0);
    }

    #[test]
    fn later_sections_get_one_separator_each() {
        let shapes = painted(|ui| {
            Section::new("First").header(ui);
            ui.label("body");
            Section::new("Second").header(ui);
            ui.label("body");
            Section::new("Third").count(2).header(ui);
        });
        assert_eq!(separator_count(&shapes), 2);
    }

    #[test]
    fn subsections_never_draw_separators() {
        let shapes = painted(|ui| {
            Section::new("Section").header(ui);
            ui.label("body");
            Section::sub("Group A").header(ui);
            ui.label("row");
            Section::sub("Group B").header(ui);
        });
        assert_eq!(separator_count(&shapes), 0);
    }

    #[test]
    fn section_title_is_body_bold_and_sub_is_small_bold() {
        let section = Section::new("t").rich_title();
        let sub = Section::sub("t").rich_title();
        assert_eq!(
            format!("{section:?}"),
            format!("{:?}", egui::RichText::new("t").strong())
        );
        assert_eq!(
            format!("{sub:?}"),
            format!("{:?}", crate::text::caption_heading("t"))
        );
    }

    fn actions_rect(width: f32) -> (egui::Rect, egui::Rect) {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        let mut title = egui::Rect::NOTHING;
        let mut action = egui::Rect::NOTHING;
        for _ in 0..3 {
            paint(&ctx, input(screen(width, 300.0)), |ui| {
                title = Section::new("Declared variables")
                    .count(3)
                    .header_with(ui, |ui| {
                        action = ui.add(crate::widgets::Button::text("Add variable")).rect;
                    })
                    .rect;
            });
        }
        (title, action)
    }

    #[test]
    fn actions_share_the_title_row_when_they_fit() {
        let (title, action) = actions_rect(400.0);
        assert!(
            action.center().y < title.bottom(),
            "action {action:?} title {title:?}"
        );
        assert!(action.left() > title.right());
    }

    #[test]
    fn actions_drop_below_the_title_when_narrow() {
        let (title, action) = actions_rect(160.0);
        assert!(
            action.top() >= title.bottom(),
            "action {action:?} title {title:?}"
        );
    }
}
