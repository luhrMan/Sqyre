//! Coordinate / search-area picker rows.

use crate::paint_ctx::CatalogPaint;
use crate::pickers::{self, ActivePicker};
use crate::preview_tooltip::PreviewTooltipCache;
use crate::theme;
use crate::{help, help as h};
use egui;
use sqyre_domain::CoordKind;
use sqyre_domain::CoordinateRef;
use sqyre_persist::CatalogView;
use sqyre_validate::EntryValidation;

/// Kind glyph is the pick button; value sits beside it. Returns true on pick.
pub(super) fn picker_display_row(
    ui: &mut egui::Ui,
    icon: &str,
    field: &sqyre_domain::FieldSpec,
    help_text: &str,
    display: &str,
) -> bool {
    let mut clicked = false;
    let tip = format!("Pick {}…", field.label);
    crate::layout::pair_leading(
        ui,
        |ui| {
            clicked = crate::widgets::entity_pick_button(ui, icon, &tip).clicked();
        },
        |ui| {
            help::tip(
                ui.label(if display.is_empty() {
                    sqyre_domain::EMPTY_UNSET
                } else {
                    display
                }),
                help_text,
            );
        },
    );
    clicked
}

pub(super) fn paint_coord_preview(
    ui: &mut egui::Ui,
    catalog: CatalogView<'_>,
    previews: &mut PreviewTooltipCache,
    coord: &CoordinateRef,
    kind: CoordKind,
) {
    if coord.is_empty() {
        return;
    }
    let mut force = false;
    crate::layout::Section::sub("Preview").header_with(ui, |ui| {
        force = ui.add(crate::widgets::Button::refresh("Refresh")).clicked();
    });
    previews.paint_for_coordinate_ref(ui, catalog, coord, kind, force, true);
}

pub(super) fn point_picker_row(
    ui: &mut egui::Ui,
    paint: &mut CatalogPaint<'_>,
    point: &mut CoordinateRef,
    picker: &mut ActivePicker,
) {
    coord_picker_row(
        ui,
        CoordRow {
            icon: crate::icons::POINT,
            field: sqyre_domain::field_spec!(Move, "point"),
            help: h::MOVE_POINT,
            kind: CoordKind::Point,
        },
        paint,
        point,
        picker,
    );
}

pub(super) fn search_area_picker_row(
    ui: &mut egui::Ui,
    field: &'static sqyre_domain::FieldSpec,
    paint: &mut CatalogPaint<'_>,
    area: &mut CoordinateRef,
    picker: &mut ActivePicker,
) {
    coord_picker_row(
        ui,
        CoordRow {
            icon: crate::icons::SEARCH_AREA,
            field,
            help: h::SEARCH_AREA,
            kind: CoordKind::SearchArea,
        },
        paint,
        area,
        picker,
    );
}

pub(super) fn cells_picker_row(
    ui: &mut egui::Ui,
    paint: &mut CatalogPaint<'_>,
    cells: &mut CoordinateRef,
    picker: &mut ActivePicker,
) {
    coord_picker_row(
        ui,
        CoordRow {
            icon: crate::icons::COLLECTION,
            field: sqyre_domain::field_spec!(ForEachCell, "cells"),
            help: h::FOREACH_CELLS,
            kind: CoordKind::SearchArea,
        },
        paint,
        cells,
        picker,
    );
}

/// Fixed chrome of one coordinate picker row: what it picks and how it reads.
#[derive(Clone, Copy)]
pub(super) struct CoordRow {
    pub icon: &'static str,
    pub field: &'static sqyre_domain::FieldSpec,
    pub help: &'static str,
    pub kind: CoordKind,
}

pub(super) fn coord_picker_row(
    ui: &mut egui::Ui,
    row: CoordRow,
    paint: &mut CatalogPaint<'_>,
    coord: &mut CoordinateRef,
    picker: &mut ActivePicker,
) {
    let CoordRow {
        icon,
        field,
        help: help_text,
        kind,
    } = row;
    let catalog = paint.catalog;
    let CatalogPaint {
        icons, previews, ..
    } = paint;
    let display = coord.display_label();
    let validation = coord_unset_validation(kind, coord);
    let color = if !validation.error.is_empty() {
        theme::tokens().danger
    } else if !validation.warning.is_empty() {
        theme::tokens().warning
    } else {
        crate::theme::tokens().text_muted
    };
    let pick_tip = format!("Pick {}…", field.label);
    pickers::coord_ref_field(
        ui,
        catalog,
        icons,
        picker,
        pickers::CoordRefFieldOpts {
            kind,
            value: coord.as_str(),
            icon,
            pick_tip: &pick_tip,
            display,
            program: coord.program(),
            color: Some(color),
            truncate: true,
            clear_tip: None,
        },
        |ui, resp| {
            if !coord.is_empty() {
                attach_coord_hover(ui, resp, catalog, previews, coord, kind, help_text);
            } else if let Some(tip) = crate::vars::pills::entry_validation_tip(&validation) {
                resp.clone().on_hover_text(tip);
            } else {
                help::tip(resp.clone(), help_text);
            }
            crate::vars::pills::paint_entry_validation_icon(ui, &validation);
        },
    );
}

pub(super) fn coord_unset_validation(kind: CoordKind, coord: &CoordinateRef) -> EntryValidation {
    if !coord.is_empty() {
        return EntryValidation::default();
    }
    // An empty reference saves; only running needs it.
    let noun = match kind {
        CoordKind::Point => "point",
        CoordKind::SearchArea => "search area",
    };
    EntryValidation {
        warning: format!("set a {noun} before running"),
        error: String::new(),
    }
}

pub(super) fn attach_coord_hover(
    ui: &mut egui::Ui,
    response: &egui::Response,
    catalog: CatalogView<'_>,
    previews: &mut PreviewTooltipCache,
    coord: &CoordinateRef,
    kind: CoordKind,
    help: &str,
) {
    let preview_kind = kind;
    previews.show_for_coordinate_ref(ui, response, catalog, coord, preview_kind, help);
}
