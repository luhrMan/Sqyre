//! Number entry: a slider bounded by the field's one range, with
//! steppers. The range bounds new entry; a stored out-of-range value
//! is kept as written and reported by validation (I20), so the entry
//! shows its true value and the slider clamps only on interaction.

use sqyre_domain::Bounded;
use std::num::NonZeroU32;

use super::icon::{glyph, ButtonIcon};

fn step(range: &Bounded) -> f64 {
    let step = (range.max - range.min) / 100.0;
    if step > 0.0 {
        step
    } else {
        1.0
    }
}

fn value_suffix(unit: Option<&str>) -> String {
    unit.map_or_else(String::new, |u| format!(" {u}"))
}

/// Bounded `f64` entry. Returns whether the value changed.
pub(crate) fn bounded_f64(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f64,
    range: &Bounded,
    unit: Option<&str>,
) -> bool {
    let mut changed = false;
    crate::layout::centred_row(ui, |ui| {
        if super::button::icon_button(
            ui,
            &ButtonIcon::Glyph(glyph::MINUS),
            &format!("Decrease {label}"),
        ) {
            // A stepper move is explicit entry, so it lands in range.
            *value = (*value - step(range)).clamp(range.min, range.max);
            changed = true;
        }
        let slider = ui.add(
            egui::Slider::new(value, range.min..=range.max)
                .show_value(false)
                .text(""),
        );
        super::labeled(&slider, egui::Role::Slider, true, label);
        changed |= slider.changed();
        if super::button::icon_button(
            ui,
            &ButtonIcon::Glyph(glyph::PLUS),
            &format!("Increase {label}"),
        ) {
            *value = (*value + step(range)).clamp(range.min, range.max);
            changed = true;
        }
        ui.label(format!("{value:.2}{}", value_suffix(unit)));
    });
    changed
}

/// Bounded `i32` entry.
pub(crate) fn bounded_i64(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut i32,
    range: &Bounded,
    unit: Option<&str>,
) -> bool {
    let min = range.min.ceil() as i32;
    let max = range.max.floor() as i32;
    let mut changed = false;
    crate::layout::centred_row(ui, |ui| {
        let one = step(range).max(1.0) as i32;
        if super::button::icon_button(
            ui,
            &ButtonIcon::Glyph(glyph::MINUS),
            &format!("Decrease {label}"),
        ) {
            *value = (*value - one).clamp(min, max);
            changed = true;
        }
        let slider = ui.add(
            egui::Slider::new(value, min..=max)
                .show_value(false)
                .text(""),
        );
        super::labeled(&slider, egui::Role::Slider, true, label);
        changed |= slider.changed();
        if super::button::icon_button(
            ui,
            &ButtonIcon::Glyph(glyph::PLUS),
            &format!("Increase {label}"),
        ) {
            *value = (*value + one).clamp(min, max);
            changed = true;
        }
        ui.label(format!("{value}{}", value_suffix(unit)));
    });
    changed
}

/// Bounded optional `u32` entry: a set-toggle plus the bounded entry.
pub(crate) fn bounded_optional_u32(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut Option<NonZeroU32>,
    range: &Bounded,
    unit: Option<&str>,
) -> bool {
    let mut changed = false;
    crate::layout::centred_row(ui, |ui| {
        let mut on = value.is_some();
        if super::checkbox::checkbox(ui, "", &mut on, label) {
            changed = true;
            *value = on.then(|| {
                NonZeroU32::new(range.min.ceil().max(1.0) as u32)
                    .expect("range min is positive here")
            });
        }
        if let Some(inner) = value.as_mut() {
            let min = range.min.ceil().max(1.0) as u32;
            let max = range.max.floor() as u32;
            let mut v = inner.get();
            changed |= bounded_u32(ui, label, &mut v, min..=max, unit, range);
            *inner = NonZeroU32::new(v).expect("bounded entry stays positive");
        }
    });
    changed
}

fn bounded_u32(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut u32,
    range: std::ops::RangeInclusive<u32>,
    unit: Option<&str>,
    bounded: &Bounded,
) -> bool {
    let mut changed = false;
    crate::layout::centred_row(ui, |ui| {
        let one = step(bounded).max(1.0) as u32;
        if super::button::icon_button(
            ui,
            &ButtonIcon::Glyph(glyph::MINUS),
            &format!("Decrease {label}"),
        ) {
            *value = (*value)
                .saturating_sub(one)
                .clamp(*range.start(), *range.end());
            changed = true;
        }
        let slider = ui.add(
            egui::Slider::new(value, range.clone())
                .show_value(false)
                .text(""),
        );
        super::labeled(&slider, egui::Role::Slider, true, label);
        changed |= slider.changed();
        if super::button::icon_button(
            ui,
            &ButtonIcon::Glyph(glyph::PLUS),
            &format!("Increase {label}"),
        ) {
            *value = (*value + one).clamp(*range.start(), *range.end());
            changed = true;
        }
        ui.label(format!("{value}{}", value_suffix(unit)));
    });
    changed
}

/// Bounded optional `f64` entry: a set-toggle plus the bounded entry.
pub(crate) fn bounded_optional_f64(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut Option<f64>,
    range: &Bounded,
    unit: Option<&str>,
) -> bool {
    let mut changed = false;
    crate::layout::centred_row(ui, |ui| {
        let mut on = value.is_some();
        if super::checkbox::checkbox(ui, "", &mut on, label) {
            changed = true;
            *value = on.then_some(range.min);
        }
        if let Some(inner) = value.as_mut() {
            changed |= bounded_f64(ui, label, inner, range, unit);
        }
    });
    changed
}

/// Unbounded `i32` entry: steppers around the value.
pub(crate) fn unbounded_i64(ui: &mut egui::Ui, label: &str, value: &mut i32) -> bool {
    let mut changed = false;
    crate::layout::centred_row(ui, |ui| {
        if super::button::icon_button(
            ui,
            &ButtonIcon::Glyph(glyph::MINUS),
            &format!("Decrease {label}"),
        ) {
            *value = value.saturating_sub(1);
            changed = true;
        }
        ui.label(value.to_string());
        if super::button::icon_button(
            ui,
            &ButtonIcon::Glyph(glyph::PLUS),
            &format!("Increase {label}"),
        ) {
            *value = value.saturating_add(1);
            changed = true;
        }
    });
    changed
}

/// Unbounded `f64` entry: steppers around the value.
pub(crate) fn unbounded_f64(ui: &mut egui::Ui, label: &str, value: &mut f64) -> bool {
    let mut changed = false;
    crate::layout::centred_row(ui, |ui| {
        if super::button::icon_button(
            ui,
            &ButtonIcon::Glyph(glyph::MINUS),
            &format!("Decrease {label}"),
        ) {
            *value -= 0.1;
            changed = true;
        }
        ui.label(format!("{value:.2}"));
        if super::button::icon_button(
            ui,
            &ButtonIcon::Glyph(glyph::PLUS),
            &format!("Increase {label}"),
        ) {
            *value += 0.1;
            changed = true;
        }
    });
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_is_a_hundredth_of_the_range() {
        let range = Bounded::new("blur", 0.0, 99.0);
        assert!((step(&range) - 0.99).abs() < 1e-9);
    }
}
