//! The one pill: a rounded fill with Small contrast text, so
//! summary pills, tag chips and markers share one radius, padding
//! and text colour everywhere (layout.md: pills are one look).
//! The radius is `Radius::Md`, and the insets are the density's
//! one gap.

use sqyre_theme::{Color, Radius, Space, Theme};

use super::drawn::{Measured, Pen, Points};
use crate::shell::to_egui_color;

/// Inset between a pill's edge and its text, per side.
pub(crate) fn pad(theme: &Theme) -> Points {
    Points::space(Space::Sm, theme.density())
}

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
pub(crate) fn pill_runs(text: &str, known: &sqyre_domain::KnownVariableNames) -> Vec<PillRun> {
    sqyre_domain::varref::segments(text)
        .into_iter()
        .map(|segment| {
            if segment.is_ref {
                PillRun::Reference {
                    known: sqyre_domain::is_known_variable(
                        known,
                        &sqyre_domain::NameKey::of(&segment.name),
                    ),
                    name: segment.name,
                }
            } else {
                PillRun::Text(segment.text)
            }
        })
        .collect()
}

/// Outer size of a pill around laid-out `text`.
pub(crate) fn pill_size(text: Measured, theme: &Theme) -> egui::Vec2 {
    let pad = pad(theme).get();
    egui::vec2(
        text.width().get() + pad * 2.0,
        text.height().get() + pad * 2.0,
    )
}

/// Paint pill chrome at `rect` with `galley` inside: [`Pill`]'s own
/// painting, and that of labels placed with a painter over a canvas
/// rather than laid out in a `Ui`.
pub(crate) fn paint_pill_galley(
    pen: &Pen<'_>,
    rect: egui::Rect,
    fill: egui::Color32,
    galley: std::sync::Arc<egui::Galley>,
    fg: egui::Color32,
    theme: &Theme,
) {
    let pad = pad(theme).get();
    pen.rect_filled(rect, Points::from(Radius::Md), fill);
    pen.galley(egui::pos2(rect.min.x + pad, rect.min.y + pad), galley, fg);
}

/// A one-line text pill in `fill`.
#[must_use = "a pill that is not shown does nothing"]
pub(crate) struct Pill<'a> {
    text: &'a str,
    fill: Color,
}

impl<'a> Pill<'a> {
    pub(crate) fn new(text: &'a str, fill: Color) -> Self {
        Self { text, fill }
    }

    /// Allocate the pill's measured size, paint its fill and text,
    /// and return the response (hover sense; the text is its
    /// accessible name).
    pub(crate) fn show(&self, ui: &mut egui::Ui, theme: &Theme) -> egui::Response {
        let font = egui::TextStyle::Small.resolve(ui.style());
        let fill = to_egui_color(self.fill);
        let fg = to_egui_color(self.fill.readable_on());
        let galley = ui.painter().layout_no_wrap(self.text.to_owned(), font, fg);
        let size = pill_size(Measured::from_size(galley.size()), theme);
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
        paint_pill_galley(&Pen::new(ui.painter()), rect, fill, galley, fg, theme);
        super::labeled(&response, egui::Role::Label, true, self.text);
        response
    }
}

/// The fill of a `{variable}` chip: its own for a `known` variable, the
/// warning's for an unknown one (`layout.md`).
pub(crate) fn chip_fill(theme: &Theme, known: bool) -> Color {
    let palette = theme.palette();
    if known {
        palette.var_ref
    } else {
        palette.action_pastels.warning
    }
}

/// `runs` as a wrapping line of text, its references as chips
/// (`fields.md`).
pub(crate) fn chip_line(ui: &mut egui::Ui, theme: &Theme, runs: &[PillRun]) {
    if let Some(text) = plain(runs) {
        ui.label(text);
        return;
    }
    crate::layout::centred_wrapped_row(ui, |ui| {
        for run in runs {
            match run {
                PillRun::Text(text) => {
                    ui.label(text);
                }
                PillRun::Reference { name, known } => {
                    Pill::new(name, chip_fill(theme, *known)).show(ui, theme);
                }
            }
        }
    });
}

/// How tall the first line of [`chip_line`] is.
pub(crate) fn chip_line_height(ui: &egui::Ui, runs: &[PillRun]) -> f32 {
    let text = ui.text_style_height(&egui::TextStyle::Body);
    match plain(runs) {
        Some(_) => text,
        None => text.max(ui.spacing().interact_size.y),
    }
}

/// The text of `runs` that hold nothing else, which is no row of chips.
fn plain(runs: &[PillRun]) -> Option<&str> {
    match runs {
        [PillRun::Text(text)] => Some(text),
        _ => None,
    }
}

/// A pill that is a button, `name` its accessible name.
pub(crate) fn pressable_pill(
    ui: &mut egui::Ui,
    theme: &Theme,
    text: &str,
    fill: Color,
    name: &str,
) -> egui::Response {
    let pill = Pill::new(text, fill)
        .show(ui, theme)
        .interact(egui::Sense::click());
    super::labeled(&pill, egui::Role::Button, true, name);
    pill
}

/// One pill for each entry of `value`, removing it when clicked.
/// Returns whether one was removed.
pub(crate) fn removable_pills<T>(
    ui: &mut egui::Ui,
    theme: &Theme,
    value: &mut Vec<T>,
    spell: impl Fn(&T) -> &str,
) -> bool {
    let mut removed = None;
    for (index, entry) in value.iter().enumerate() {
        let text = format!("{}  \u{d7}", spell(entry));
        let remove = format!("Remove {}", spell(entry));
        let pill = pressable_pill(ui, theme, &text, theme.palette().accent, &remove);
        crate::surface::tip(ui, &pill, &remove);
        if pill.clicked() {
            removed = Some(index);
        }
    }
    removed.map(|index| value.remove(index)).is_some()
}

/// What a tag filter's menu does.
#[derive(Clone, Copy)]
enum FilterPick {
    Flip,
    Remove,
}

/// One pill for each tag filter of `value`, green for an included tag
/// and red for an excluded one (`fields.md`). A click turns one into the
/// other; its menu does too, or removes it. Returns whether any changed.
pub(crate) fn filter_pills(
    ui: &mut egui::Ui,
    theme: &Theme,
    value: &mut Vec<sqyre_domain::TagFilter>,
) -> bool {
    use super::icon::glyph;
    use super::list::{menu_pick, row_menu_open, MenuItem};
    use super::ButtonKind;
    let mut picked = None;
    for (index, filter) in value.iter().enumerate() {
        let tint = crate::TargetTint::of(filter);
        let Some(colors) = tint.colors(theme) else {
            continue;
        };
        let (does, flips, icon) = if filter.is_include() {
            ("Includes", "Exclude", glyph::MINUS)
        } else {
            ("Excludes", "Include", glyph::PLUS)
        };
        let tag = filter.tag().as_str();
        let text = format!("{}{tag}", tint.sign());
        let name = format!("{does} {tag}");
        let pill = pressable_pill(ui, theme, &text, colors.line.text_fill(), &name);
        crate::surface::tip(ui, &pill, &name);
        if pill.clicked() {
            picked = Some((index, FilterPick::Flip));
        }
        let (open, anchor) =
            row_menu_open(ui, pill.rect, pill.secondary_clicked(), pill.has_focus());
        let items = [
            MenuItem::new(Ok(FilterPick::Flip), flips, icon, ButtonKind::Neutral),
            MenuItem::new(
                Ok(FilterPick::Remove),
                "Remove",
                glyph::TRASH,
                ButtonKind::Danger,
            ),
        ];
        let id = ui.make_persistent_id(("tag-filter", tag));
        if let Some(pick) = menu_pick(ui, theme, id, anchor, open, items.chunks(1)) {
            picked = Some((index, pick));
        }
    }
    match picked {
        Some((index, FilterPick::Flip)) => {
            let filter = &value[index];
            value[index] = sqyre_domain::TagFilter::of(!filter.is_include(), filter.tag());
        }
        Some((index, FilterPick::Remove)) => {
            value.remove(index);
        }
        None => {}
    }
    picked.is_some()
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
        let known = sqyre_domain::known_variable_set([sqyre_domain::EntityName::<
            sqyre_domain::kind::Variable,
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
