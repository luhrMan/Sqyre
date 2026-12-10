//! Shared Image Search match controls (tolerance, blur, scale, method, plane flip).

use crate::help as h;
use crate::widgets::FieldLabel;
use crate::widgets::{bounded_field, combo_enum};
use egui;
use sqyre_domain::{field_spec, MatchMethod, PlaneFlip};

fn tolerance_help(method: MatchMethod) -> &'static str {
    if method == MatchMethod::SqdiffNormed {
        h::IS_TOLERANCE_SQDIFF
    } else {
        h::IS_TOLERANCE
    }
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
    let tol_help = tolerance_help(*match_method);
    bounded_field(
        ui,
        egui_phosphor::regular::FADERS,
        field_spec!(bounded ImageSearch, "tolerance"),
        tol_help,
        tolerance,
        |d| d.speed(0.01).max_decimals(3),
    );
    bounded_field(
        ui,
        egui_phosphor::regular::DROP,
        field_spec!(bounded ImageSearch, "blur"),
        h::IS_BLUR,
        blur,
        |d| d.speed(1),
    );
    bounded_field(
        ui,
        egui_phosphor::regular::ARROWS_IN_SIMPLE,
        field_spec!(bounded ImageSearch, "matchscalepercent"),
        h::IS_MATCH_SCALE,
        match_scale_percent,
        |d| d.speed(1).suffix("%"),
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

/// Match method combo only (everyday [`MatchMethod::label`] names).
pub(crate) fn paint_match_method(ui: &mut egui::Ui, match_method: &mut MatchMethod) {
    combo_enum(
        ui,
        FieldLabel::of(
            egui_phosphor::regular::FUNCTION,
            field_spec!(ImageSearch, "matchmethod"),
            h::IS_METHOD,
        ),
        match_method,
        &MatchMethod::UI_ORDER,
        MatchMethod::label,
    );
}

/// Plane flip combo (Image Search Advanced + Match Check).
pub(crate) fn paint_plane_flip(ui: &mut egui::Ui, plane_flip: &mut PlaneFlip) {
    combo_enum(
        ui,
        FieldLabel::of(
            egui_phosphor::regular::ARROWS_LEFT_RIGHT,
            field_spec!(ImageSearch, "planeflip"),
            h::IS_PLANE_FLIP,
        ),
        plane_flip,
        PlaneFlip::ALL,
        PlaneFlip::label,
    );
}
