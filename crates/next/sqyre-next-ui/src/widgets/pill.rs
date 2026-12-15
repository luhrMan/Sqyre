//! The one pill: a rounded fill with Small contrast text, so
//! summary pills, tag chips and markers share one radius, padding
//! and text colour everywhere (layout.md: pills are one look).
//! Today's `widgets/pill.rs` chrome, rebuilt on theme steps: the
//! radius is `Radius::Md`, the insets are `Space::Sm` × `Space::Xs`
//! (today's 4×2 pad), and the text colour is the theme's
//! `readable_on` answer for the fill.

use sqyre_next_theme::{Color, Radius, Space};

use super::drawn::{Measured, Pen, Points};
use crate::shell::to_egui_color;

/// Inset between a pill's edge and its text, per side: today's
/// 4×2 pad as theme steps.
pub(crate) const PAD_X: Points = Points::measured(Space::Sm.points());
pub(crate) const PAD_Y: Points = Points::measured(Space::Xs.points());

/// Inset per side inside a nested chip (a variable reference
/// inside a pill, `fields.md`): smaller than the outer pad, so
/// a pill holding a chip keeps the plain pill's band height.
pub(crate) const CHIP_PAD_X: Points = Points::measured(Space::Xs.points());
pub(crate) const CHIP_PAD_Y: Points = Points::measured(Space::Xs.points() * 0.5);

/// One run of a pill's text: plain, or a `{variable}` reference
/// drawn as a nested chip — `known` false paints it in the
/// warning colour (`fields.md`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PillRun {
    Text(String),
    Reference { name: String, known: bool },
}

/// Split a pill's text into plain and reference runs (the
/// domain's variable grammar, `varref::segments`): a reference
/// run carries its name without braces, known when the selected
/// macro knows it.
pub(crate) fn pill_runs(text: &str, known: &sqyre_next_domain::KnownVariableNames) -> Vec<PillRun> {
    sqyre_next_domain::varref::segments(text)
        .into_iter()
        .map(|segment| {
            if segment.is_ref {
                PillRun::Reference {
                    known: sqyre_next_domain::is_known_variable(
                        known,
                        &sqyre_next_domain::NameKey::of(&segment.name),
                    ),
                    name: segment.name,
                }
            } else {
                PillRun::Text(segment.text)
            }
        })
        .collect()
}

/// Outer size of a pill around laid-out `text` (today's `pill_size`).
pub(crate) fn pill_size(text: Measured) -> egui::Vec2 {
    egui::vec2(
        text.width().get() + PAD_X.get() * 2.0,
        text.height().get() + PAD_Y.get() * 2.0,
    )
}

/// Paint pill chrome at `rect` with `galley` inside, for labels
/// placed with a painter over a canvas rather than laid out in a `Ui`.
pub(crate) fn paint_pill_galley(
    pen: &Pen<'_>,
    rect: egui::Rect,
    fill: egui::Color32,
    galley: std::sync::Arc<egui::Galley>,
    fg: egui::Color32,
) {
    pen.rect_filled(rect, Points::from(Radius::Md), fill);
    pen.galley(
        egui::pos2(rect.min.x + PAD_X.get(), rect.min.y + PAD_Y.get()),
        galley,
        fg,
    );
}

/// A one-line text pill in `fill`.
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "exercised by the Pill fixture until its page consumers (tag editors, row summaries) land"
    )
)]
#[must_use = "a pill that is not shown does nothing"]
pub(crate) struct Pill<'a> {
    text: &'a str,
    fill: Color,
}

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "exercised by the Pill fixture until its page consumers (tag editors, row summaries) land"
    )
)]
impl<'a> Pill<'a> {
    pub(crate) fn new(text: &'a str, fill: Color) -> Self {
        Self { text, fill }
    }

    /// Allocate the pill's measured size, paint its fill and text,
    /// and return the response (hover sense; the text is its
    /// accessible name).
    pub(crate) fn show(&self, ui: &mut egui::Ui) -> egui::Response {
        let font = egui::TextStyle::Small.resolve(ui.style());
        let fill = to_egui_color(self.fill);
        let fg = to_egui_color(self.fill.readable_on());
        let text = Measured::text(ui, self.text, font.clone(), fg);
        let size = egui::vec2(
            text.width().get() + PAD_X.get() * 2.0,
            text.height().get() + PAD_Y.get() * 2.0,
        );
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
        let pen = Pen::new(ui.painter());
        pen.rect_filled(rect, Points::from(Radius::Md), fill);
        let galley = pen.layout_no_wrap(self.text.to_owned(), font, fg);
        pen.galley(
            egui::pos2(rect.min.x + PAD_X.get(), rect.min.y + PAD_Y.get()),
            galley,
            fg,
        );
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, self.text));
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pill holding references splits into plain runs and
    /// reference chips (`fields.md`): known names chip known,
    /// unknown ones chip unknown, and `${…}` / `{{…}}` stay
    /// plain text.
    #[test]
    fn pill_runs_split_references_and_mark_the_unknown() {
        let known = sqyre_next_domain::known_variable_set([sqyre_next_domain::EntityName::<
            sqyre_next_domain::kind::Variable,
        >::new("score")]);
        assert_eq!(
            pill_runs("{score} + {missing}", &known),
            vec![
                PillRun::Reference {
                    name: "score".to_string(),
                    known: true,
                },
                PillRun::Text(" + ".to_string()),
                PillRun::Reference {
                    name: "missing".to_string(),
                    known: false,
                },
            ]
        );
        assert_eq!(
            pill_runs("plain", &known),
            vec![PillRun::Text("plain".to_string())]
        );
        assert_eq!(
            pill_runs("${score}", &known),
            vec![PillRun::Text("${score}".to_string())],
            "a dollar brace opens nothing"
        );
        assert_eq!(
            pill_runs("{{score}}", &known),
            vec![PillRun::Text("{{score}}".to_string())],
            "a doubled brace is literal"
        );
        assert_eq!(
            pill_runs("{SCORE}", &known),
            vec![PillRun::Reference {
                name: "SCORE".to_string(),
                known: true,
            }],
            "names compare as names do"
        );
        assert!(
            pill_runs("", &known).is_empty(),
            "an empty pill has no runs"
        );
    }
}
