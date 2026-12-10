//! Shared Image Search match controls (tolerance, blur, scale, method, plane flip).

use crate::help as h;
use crate::widgets::FieldLabel;
use crate::widgets::{combo_enum, drag_field, NumEntry};
use egui;
use sqyre_domain::{Bounded, MatchMethod, PlaneFlip};

fn tolerance_help(method: MatchMethod) -> &'static str {
    if method == MatchMethod::SqdiffNormed {
        h::IS_TOLERANCE_SQDIFF
    } else {
        h::IS_TOLERANCE
    }
}

pub(crate) fn configure_match_blur_drag<Num: egui::emath::Numeric>(
    d: NumEntry<'_, Num>,
) -> NumEntry<'_, Num> {
    d.speed(1).range(Bounded::BLUR.range::<i32>())
}

pub(crate) fn configure_match_scale_drag<Num: egui::emath::Numeric>(
    d: NumEntry<'_, Num>,
) -> NumEntry<'_, Num> {
    d.speed(1)
        .range(Bounded::MATCH_SCALE_PERCENT.range::<i32>())
        .suffix("%")
}

pub(crate) fn configure_match_tolerance_drag<Num: egui::emath::Numeric>(
    d: NumEntry<'_, Num>,
) -> NumEntry<'_, Num> {
    d.speed(0.01)
        .range(Bounded::MATCH_TOLERANCE.range::<f64>())
        .max_decimals(3)
}

/// Tolerance + blur + match scale (+ optional method combo).
pub(crate) fn paint_match_settings(
    ui: &mut egui::Ui,
    tolerance: &mut f64,
    blur: &mut i32,
    match_scale_percent: &mut i32,
    match_method: &mut MatchMethod,
    show_method: bool,
) {
    *blur = Bounded::BLUR.clamp(*blur);
    *match_scale_percent = Bounded::MATCH_SCALE_PERCENT.clamp(*match_scale_percent);
    *tolerance = Bounded::MATCH_TOLERANCE.clamp(*tolerance);

    let tol_help = tolerance_help(*match_method);
    drag_field(
        ui,
        FieldLabel::new(egui_phosphor::regular::FADERS, "Tolerance", tol_help),
        tolerance,
        configure_match_tolerance_drag,
    );
    drag_field(
        ui,
        FieldLabel::new(egui_phosphor::regular::DROP, "Blur", h::IS_BLUR),
        blur,
        configure_match_blur_drag,
    );
    drag_field(
        ui,
        FieldLabel::new(
            egui_phosphor::regular::ARROWS_IN_SIMPLE,
            "Match scale",
            h::IS_MATCH_SCALE,
        ),
        match_scale_percent,
        configure_match_scale_drag,
    );
    if show_method {
        paint_match_method(ui, match_method);
    }
}

/// Tolerance, blur, and scale, then `advanced` for the method (and any siblings).
///
/// The caller owns the disclosure: image search uses `tip_advanced`; forms use
/// `Disclosure::advanced`. `advanced` receives `match_method` so it is not borrowed
/// twice.
pub(crate) fn paint_match_settings_advanced(
    ui: &mut egui::Ui,
    tolerance: &mut f64,
    blur: &mut i32,
    match_scale_percent: &mut i32,
    match_method: &mut MatchMethod,
    advanced: impl FnOnce(&mut egui::Ui, &mut MatchMethod),
) {
    paint_match_settings(
        ui,
        tolerance,
        blur,
        match_scale_percent,
        match_method,
        false,
    );
    advanced(ui, match_method);
}

/// Match method combo only (everyday [`MatchMethod::ui_label`] names).
pub(crate) fn paint_match_method(ui: &mut egui::Ui, match_method: &mut MatchMethod) {
    combo_enum(
        ui,
        FieldLabel::new(egui_phosphor::regular::FUNCTION, "Method", h::IS_METHOD),
        match_method,
        &MatchMethod::UI_ORDER,
        MatchMethod::ui_label,
    );
}

/// Plane flip combo (Image Search Advanced + Match Check).
pub(crate) fn paint_plane_flip(ui: &mut egui::Ui, plane_flip: &mut PlaneFlip) {
    combo_enum(
        ui,
        FieldLabel::new(
            egui_phosphor::regular::ARROWS_LEFT_RIGHT,
            "Plane flip",
            h::IS_PLANE_FLIP,
        ),
        plane_flip,
        &PlaneFlip::ALL,
        PlaneFlip::ui_label,
    );
}
