//! Number entry: a value to type or drag, then the brand S split
//! into its two strokes, the upper to increase and the lower to
//! decrease. The range bounds new entry; a stored out-of-range value
//! is kept as written and reported by validation (I20), so the entry
//! shows its true value and clamps only on interaction.

use egui::emath::Numeric;
use sqyre_domain::{Bounded, FieldSpec};
use sqyre_theme::{brand_s, Radius, Size};

use super::drawn::{Pen, Points};
use super::texture::{TextureKey, TextureStore};
use crate::view::{Rest, ShowCx};

/// One click's move: a hundredth of the range, in whole units for a
/// whole number.
fn step<N: Numeric>(range: Option<&Bounded>) -> f64 {
    let step = range.map_or(0.1, |range| (range.max - range.min) / 100.0);
    if N::INTEGRAL {
        step.floor().max(1.0)
    } else if step > 0.0 {
        step
    } else {
        1.0
    }
}

/// The most decimals a number shows.
const MOST_DECIMALS: usize = 2;

/// The one number entry. Returns whether the value changed.
pub(crate) fn number<N: Numeric>(
    cx: &mut ShowCx<'_>,
    spec: &FieldSpec,
    value: &mut N,
    range: Option<&Bounded>,
) -> bool {
    number_reserving(cx, spec, value, range, 0.0)
}

/// [`number`] leaving `reserve` after its split S, for a button that
/// follows it in the pair.
#[expect(
    clippy::disallowed_methods,
    reason = "the number entry primitive wraps the raw egui DragValue"
)]
pub(crate) fn number_reserving<N: Numeric>(
    cx: &mut ShowCx<'_>,
    spec: &FieldSpec,
    value: &mut N,
    range: Option<&Bounded>,
    reserve: f32,
) -> bool {
    let step = step::<N>(range);
    let bounds = range.map_or(N::MIN.to_f64()..=N::MAX.to_f64(), |r| r.min..=r.max);
    let suffix = spec.unit.map_or_else(String::new, |u| format!(" {u}"));
    let (
        ui,
        Rest {
            theme, textures, ..
        },
    ) = cx.split();
    let (changed, entry) = crate::layout::centred_row(ui, |ui| {
        // The field's pair is the box, so the value rests bare in it.
        let rest = &mut ui.visuals_mut().widgets.inactive;
        rest.weak_bg_fill = egui::Color32::TRANSPARENT;
        rest.bg_stroke = egui::Stroke::NONE;
        let room = ui.available_width() - split_s_width(ui) - reserve;
        let least = &mut ui.spacing_mut().interact_size.x;
        *least = least.max(room);
        let entry = egui::DragValue::new(value)
            .speed(step)
            .range(bounds.clone())
            .clamp_existing_to_range(false)
            .max_decimals(MOST_DECIMALS)
            .suffix(suffix);
        // Shown or typed, the number starts at the left of the pair's own
        // padding, like a text box's text.
        let row = egui::Layout::left_to_right(egui::Align::Center);
        let row = row.with_main_align(egui::Align::Min);
        let entry = ui.with_layout(row, |ui| {
            ui.spacing_mut().button_padding.x = 0.0;
            ui.add(entry)
        });
        let entry = entry.inner;
        super::labeled(&entry, egui::Role::SpinButton, true, spec.label);
        super::text_edit::keep_in_view(ui, &entry);
        let accent = crate::shell::to_egui_color(theme.palette().accent);
        let delta = split_s(ui, textures, spec.label, entry.rect.height(), accent);
        if delta != 0.0 {
            let next = value.to_f64() + delta * step;
            *value = N::from_f64(next.clamp(*bounds.start(), *bounds.end()));
        }
        (entry.changed() || delta != 0.0, entry)
    });
    cx.field_control(&entry);
    changed
}

/// The room the split S takes after the number.
fn split_s_width(ui: &egui::Ui) -> f32 {
    Size::IconMark.points() + ui.spacing().item_spacing.x
}

/// How wide a number's box and its split S are, showing either end of
/// `range` with its unit, or `value` where that is wider: nothing
/// bounds one with no range, or one stored out of its range.
pub(crate) fn number_width(
    ui: &egui::Ui,
    spec: &FieldSpec,
    value: Option<f64>,
    range: Option<&Bounded>,
) -> f32 {
    let unit = spec
        .unit
        .map_or_else(String::new, |unit| format!(" {unit}"));
    let ends = range.map(|range| [range.min, range.max]);
    let shown = ends.into_iter().flatten().chain(value);
    let texts: Vec<_> = shown
        .map(|number| {
            let number = egui::emath::format_with_decimals_in_range(number, 0..=MOST_DECIMALS);
            format!("{number}{unit}")
        })
        .collect();
    let number = super::choice_width(ui, texts.iter().map(String::as_str));
    number.max(ui.spacing().interact_size.x) + split_s_width(ui)
}

/// The split S: `1.0` when its upper stroke is clicked, `-1.0` for
/// its lower, else `0.0`.
fn split_s(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    label: &str,
    height: f32,
    color: egui::Color32,
) -> f64 {
    let size = egui::vec2(Size::IconMark.points(), height);
    let (rect, column) = ui.allocate_exact_size(size, egui::Sense::hover());
    let glyph = super::spinner::s_rect(rect.scale_from_center(brand_s::FACE_FILL));
    let (upper, lower) = rect.split_top_bottom_at_fraction(0.5);
    let mut delta = 0.0;
    for (up, half, name) in [(true, upper, "Increase"), (false, lower, "Decrease")] {
        let response = ui.interact(half, column.id.with(name), egui::Sense::click());
        let name = format!("{name} {label}");
        super::labeled(&response, egui::Role::Button, true, &name);
        crate::surface::tip(ui, &response, &name);
        let pen = Pen::new(ui.painter());
        if response.hovered() || response.has_focus() {
            let wash = ui.visuals().selection.bg_fill;
            pen.rect_filled(half, Points::from(Radius::Xs), wash);
        }
        let key = TextureKey::StepperHalf { up };
        let options = egui::TextureOptions::LINEAR;
        let tex = textures.get_or_load(ui.ctx(), key, "sqyre-stepper", options, || {
            let mask = brand_s::half_mask(up);
            let ink = mask.alpha.iter().copied();
            let pixels = ink.map(egui::Color32::from_white_alpha).collect();
            egui::ColorImage::new([mask.w as usize, mask.h as usize], pixels)
        });
        pen.image(tex.id(), glyph, super::image_view::full_uv(), color);
        if response.clicked() {
            delta = if up { 1.0 } else { -1.0 };
        }
    }
    delta
}

/// An optional number: a set-toggle (starting at `first`), then
/// `edit` while it is set.
pub(crate) fn optional<T>(
    cx: &mut ShowCx<'_>,
    label: &str,
    value: &mut Option<T>,
    first: T,
    edit: impl FnOnce(&mut ShowCx<'_>, &mut T) -> bool,
) -> bool {
    cx.horizontal(|row| {
        let mut on = value.is_some();
        let response = super::checkbox::checkbox_response(row.ui(), "", &mut on, label);
        row.field_control(&response);
        let toggled = response.changed();
        if toggled {
            *value = on.then_some(first);
        }
        value.as_mut().is_some_and(|value| edit(row, value)) || toggled
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_is_a_hundredth_of_the_range() {
        let range = Bounded::new("blur", 0.0, 99.0);
        assert!((step::<f64>(Some(&range)) - 0.99).abs() < 1e-9);
        assert_eq!(step::<i32>(Some(&range)), 1.0, "a whole number steps whole");
    }
}
