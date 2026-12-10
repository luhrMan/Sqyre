//! Shared scaffold for the detection actions (Image Search, OCR, Find Pixel).
//!
//! Primary fields stay visible, including output coords and wait/order (common
//! path). Wait mode is Once / Until appears / Until disappears; repeat-as-loop
//! sits under a named disclosure. Image Search match method and OCR preprocess
//! flags stay under a collapsed Advanced section.

use super::edit_fields::{
    coords_editor, detection_branch_editor, search_area_section, var_ref_field,
};
use super::targets_editor;
use crate::action_tooltip::sections::tip_advanced;
use crate::help as h;
use crate::layout::wrap_unit;
use crate::layout::{card, wrapped_card};
use crate::paint_ctx::{CatalogPaint, VarScope};
use crate::pickers::ActivePicker;
use crate::vars::VarTheme;
use crate::widgets::{bounded_field, combo_enum, match_settings, text_field, W_VAR};
use crate::widgets::{FieldLabel, TextWidth};
use egui;
use sqyre_domain::field_spec;
use sqyre_domain::{
    parse_hex_color, CoordinateRef, DetectionBranch, FieldSpec, FindPixelData, ImageSearchData,
    MatchMethod, OcrData, OcrMatchMode,
};
use sqyre_hotkeys::ScreenClickBridge;

/// Name + search area — the always-visible detection header.
fn detection_primary_header(
    ui: &mut egui::Ui,
    paint: &mut CatalogPaint<'_>,
    picker: &mut ActivePicker,
    name: (&'static FieldSpec, &mut String),
    search_area: (&'static FieldSpec, &mut CoordinateRef),
) {
    let (name_field, name) = name;
    let (area_field, search_area) = search_area;
    wrapped_card(ui, |ui| {
        text_field(
            ui,
            FieldLabel::of(egui_phosphor::regular::TEXT_T, name_field, h::NAME),
            name,
            TextWidth::Standard,
        );
    });
    search_area_section(ui, area_field, paint, search_area, picker);
}

/// Output coords + wait/order — common path for detection actions (always visible).
fn detection_common_fields(
    ui: &mut egui::Ui,
    theme: VarTheme<'_>,
    detection: &mut DetectionBranch,
) {
    wrapped_card(ui, |ui| {
        coords_editor(ui, &mut detection.coords, theme);
    });
    detection_branch_editor(ui, detection);
}

fn match_method_editor(ui: &mut egui::Ui, match_method: &mut MatchMethod) {
    match_settings::paint_match_method(ui, match_method);
}

pub(super) fn paint_image_search_fields(
    ui: &mut egui::Ui,
    paint: &mut CatalogPaint<'_>,
    picker: &mut ActivePicker,
    theme: VarTheme<'_>,
    data: &mut ImageSearchData,
) {
    let ImageSearchData {
        name,
        targets,
        target_tags,
        search_area,
        tolerance,
        blur,
        match_scale_percent,
        match_method,
        plane_flip,
        sort_by,
        sort_then,
        tag_priority,
        detection,
    } = data;
    let name = (field_spec!(ImageSearch, "name"), name);
    let search_area = (field_spec!(ImageSearch, "searcharea"), search_area);
    detection_primary_header(ui, paint, picker, name, search_area);
    card(ui, |ui| {
        targets_editor(
            ui,
            paint.catalog,
            paint.icons,
            super::TargetsSortEdit {
                targets,
                target_tags,
                sort_by,
                sort_then,
                tag_priority,
            },
            picker,
        );
    });
    wrapped_card(ui, |ui| {
        match_settings::paint_match_settings(
            ui,
            tolerance,
            blur,
            match_scale_percent,
            match_method,
            false,
        );
    });
    detection_common_fields(ui, theme, detection);
    tip_advanced(ui, |ui| {
        wrapped_card(ui, |ui| {
            match_method_editor(ui, match_method);
            match_settings::paint_plane_flip(ui, plane_flip);
        });
    });
}

pub(super) fn paint_ocr_fields(
    ui: &mut egui::Ui,
    paint: &mut CatalogPaint<'_>,
    picker: &mut ActivePicker,
    vars: VarScope<'_>,
    data: &mut OcrData,
) {
    let OcrData {
        name,
        target,
        search_area,
        output_variable,
        match_mode,
        case_sensitive,
        blur,
        min_threshold,
        resize,
        grayscale,
        threshold_otsu,
        threshold_invert,
        detection,
    } = data;
    let name = (field_spec!(Ocr, "name"), name);
    let search_area = (field_spec!(Ocr, "searcharea"), search_area);
    detection_primary_header(ui, paint, picker, name, search_area);
    wrapped_card(ui, |ui| {
        crate::vars::pills::var_name_text_edit(
            ui,
            egui_phosphor::regular::BRACKETS_CURLY,
            field_spec!(Ocr, "outputvariable").label,
            output_variable,
            vars.theme,
            W_VAR,
            h::OCR_OUTPUT,
        );
        var_ref_field(
            ui,
            egui_phosphor::regular::TEXT_T,
            field_spec!(Ocr, "target"),
            target,
            h::OCR_TARGET,
            W_VAR,
            vars,
        );
        combo_enum(
            ui,
            FieldLabel::of(
                egui_phosphor::regular::EQUALS,
                field_spec!(Ocr, "matchmode"),
                h::OCR_MATCH,
            ),
            match_mode,
            OcrMatchMode::ALL,
            OcrMatchMode::label,
        );
        ui.add(
            crate::widgets::Checkbox::new(case_sensitive, field_spec!(Ocr, "casesensitive").label)
                .tip(h::OCR_CASE_SENSITIVE),
        );
    });
    wrapped_card(ui, |ui| {
        bounded_field(
            ui,
            egui_phosphor::regular::DROP,
            field_spec!(bounded Ocr, "blur"),
            h::OCR_BLUR,
            blur,
            |d| d.speed(1),
        );
        bounded_field(
            ui,
            egui_phosphor::regular::FADERS,
            field_spec!(bounded Ocr, "minthreshold"),
            h::OCR_MIN_THRESHOLD,
            min_threshold,
            |d| d.speed(1),
        );
    });
    detection_common_fields(ui, vars.theme, detection);
    tip_advanced(ui, |ui| {
        wrapped_card(ui, |ui| {
            bounded_field(
                ui,
                egui_phosphor::regular::ARROWS_OUT,
                field_spec!(bounded Ocr, "resize"),
                h::OCR_RESIZE,
                resize,
                |d| d.speed(0.01),
            );
            ui.add(
                crate::widgets::Checkbox::new(grayscale, field_spec!(Ocr, "grayscale").label)
                    .tip(h::OCR_GRAYSCALE),
            );
            ui.add(
                crate::widgets::Checkbox::new(
                    threshold_otsu,
                    field_spec!(Ocr, "thresholdotsu").label,
                )
                .tip(h::OCR_OTSU),
            );
            ui.add(
                crate::widgets::Checkbox::new(
                    threshold_invert,
                    field_spec!(Ocr, "thresholdinvert").label,
                )
                .tip(h::OCR_INVERT),
            );
        });
    });
}

pub(super) fn paint_find_pixel_fields(
    ui: &mut egui::Ui,
    paint: &mut CatalogPaint<'_>,
    picker: &mut ActivePicker,
    vars: VarScope<'_>,
    screen_click: &ScreenClickBridge,
    data: &mut FindPixelData,
) {
    let FindPixelData {
        name,
        search_area,
        target_color,
        color_tolerance,
        detection,
    } = data;
    let name = (field_spec!(FindPixel, "name"), name);
    let search_area = (field_spec!(FindPixel, "searcharea"), search_area);
    detection_primary_header(ui, paint, picker, name, search_area);
    wrapped_card(ui, |ui| {
        wrap_unit(ui, |ui| {
            var_ref_field(
                ui,
                egui_phosphor::regular::EYEDROPPER,
                field_spec!(FindPixel, "targetcolor"),
                target_color,
                h::PIXEL_COLOR,
                W_VAR,
                vars,
            );
            if let Some(rgba) = parse_hex_color(target_color) {
                let size = egui::vec2(16.0, 16.0);
                let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                ui.painter().rect(
                    rect,
                    3.0,
                    crate::theme::rgba(rgba),
                    crate::theme::tokens().frame_stroke(),
                    egui::StrokeKind::Outside,
                );
            }
            if ui
                .add_enabled(
                    !screen_click.is_armed(),
                    crate::widgets::Button::record("Click on screen to sample pixel color"),
                )
                .clicked()
            {
                screen_click.arm_color();
            }
        });
        bounded_field(
            ui,
            egui_phosphor::regular::FADERS,
            field_spec!(bounded FindPixel, "colortolerance"),
            h::PIXEL_TOLERANCE,
            color_tolerance,
            |d| d.speed(1),
        );
    });
    detection_common_fields(ui, vars.theme, detection);
}
