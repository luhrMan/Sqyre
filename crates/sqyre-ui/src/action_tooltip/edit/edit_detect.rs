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
use crate::action_tooltip::sections::{tip_advanced, tip_section, tip_wrapped_section};
use crate::help as h;
use crate::layout::wrap_unit;
use crate::paint_ctx::{CatalogPaint, VarScope};
use crate::pickers::ActivePicker;
use crate::vars::VarTheme;
use crate::widgets::{
    combo_enum, configure_match_blur_drag, drag_field, match_settings, text_field, W_VAR,
};
use crate::widgets::{FieldLabel, TextWidth};
use egui;
use sqyre_domain::{
    clamp_color_tolerance, clamp_ocr_resize, clamp_ocr_threshold, parse_hex_color, CoordinateRef,
    DetectionBranch, FindPixelData, ImageSearchData, MatchMethod, OcrData, OcrMatchMode,
    MAX_COLOR_TOLERANCE, MAX_OCR_RESIZE, MAX_OCR_THRESHOLD, MIN_COLOR_TOLERANCE, MIN_OCR_RESIZE,
    MIN_OCR_THRESHOLD,
};
use sqyre_hotkeys::ScreenClickBridge;

/// Name + search area — the always-visible detection header.
fn detection_primary_header(
    ui: &mut egui::Ui,
    paint: &mut CatalogPaint<'_>,
    picker: &mut ActivePicker,
    name: &mut String,
    search_area: &mut CoordinateRef,
) {
    tip_wrapped_section(ui, |ui| {
        text_field(
            ui,
            FieldLabel::new(egui_phosphor::regular::TEXT_T, "Name", h::NAME),
            name,
            TextWidth::Standard,
        );
    });
    search_area_section(ui, paint, search_area, picker);
}

/// Output coords + wait/order — common path for detection actions (always visible).
fn detection_common_fields(
    ui: &mut egui::Ui,
    theme: VarTheme<'_>,
    detection: &mut DetectionBranch,
) {
    tip_wrapped_section(ui, |ui| {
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
    detection_primary_header(ui, paint, picker, name, search_area);
    tip_section(ui, |ui| {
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
    tip_wrapped_section(ui, |ui| {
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
        tip_wrapped_section(ui, |ui| {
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
    detection_primary_header(ui, paint, picker, name, search_area);
    tip_wrapped_section(ui, |ui| {
        crate::vars::pills::var_name_text_edit(
            ui,
            egui_phosphor::regular::BRACKETS_CURLY,
            "Output variable",
            output_variable,
            vars.theme,
            W_VAR,
            h::OCR_OUTPUT,
        );
        var_ref_field(
            ui,
            egui_phosphor::regular::TEXT_T,
            "Target",
            target,
            h::OCR_TARGET,
            W_VAR,
            vars,
        );
        combo_enum(
            ui,
            FieldLabel::new(egui_phosphor::regular::EQUALS, "Match", h::OCR_MATCH),
            match_mode,
            &OcrMatchMode::ALL,
            OcrMatchMode::ui_label,
        );
        ui.add(
            crate::widgets::Checkbox::new(case_sensitive, "Case sensitive")
                .tip(h::OCR_CASE_SENSITIVE),
        );
    });
    tip_wrapped_section(ui, |ui| {
        *blur = sqyre_domain::clamp_match_blur(*blur);
        drag_field(
            ui,
            FieldLabel::new(egui_phosphor::regular::DROP, "Blur", h::OCR_BLUR),
            blur,
            configure_match_blur_drag,
        );
        *min_threshold = clamp_ocr_threshold(*min_threshold);
        drag_field(
            ui,
            FieldLabel::new(
                egui_phosphor::regular::FADERS,
                "Min threshold",
                h::OCR_MIN_THRESHOLD,
            ),
            min_threshold,
            |d| d.speed(1).range(MIN_OCR_THRESHOLD..=MAX_OCR_THRESHOLD),
        );
    });
    detection_common_fields(ui, vars.theme, detection);
    tip_advanced(ui, |ui| {
        tip_wrapped_section(ui, |ui| {
            *resize = clamp_ocr_resize(*resize);
            drag_field(
                ui,
                FieldLabel::new(egui_phosphor::regular::ARROWS_OUT, "Resize", h::OCR_RESIZE),
                resize,
                |d| d.speed(0.01).range(MIN_OCR_RESIZE..=MAX_OCR_RESIZE),
            );
            ui.add(crate::widgets::Checkbox::new(grayscale, "Grayscale").tip(h::OCR_GRAYSCALE));
            ui.add(
                crate::widgets::Checkbox::new(threshold_otsu, "Auto black/white cutoff")
                    .tip(h::OCR_OTSU),
            );
            ui.add(
                crate::widgets::Checkbox::new(threshold_invert, "Invert light/dark")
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
    detection_primary_header(ui, paint, picker, name, search_area);
    tip_wrapped_section(ui, |ui| {
        wrap_unit(ui, |ui| {
            var_ref_field(
                ui,
                egui_phosphor::regular::EYEDROPPER,
                "Target color",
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
        *color_tolerance = clamp_color_tolerance(*color_tolerance);
        drag_field(
            ui,
            FieldLabel::new(
                egui_phosphor::regular::FADERS,
                "Color tolerance",
                h::PIXEL_TOLERANCE,
            ),
            color_tolerance,
            |d| d.speed(1).range(MIN_COLOR_TOLERANCE..=MAX_COLOR_TOLERANCE),
        );
    });
    detection_common_fields(ui, vars.theme, detection);
}
