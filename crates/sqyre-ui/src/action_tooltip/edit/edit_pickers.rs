//! Coordinate / search-area picker rows.

use crate::paint_ctx::CatalogPaint;
use crate::pickers::{self, ActivePicker, CoordKind};
use crate::preview_tooltip::{PreviewKind, PreviewTooltipCache};
use crate::theme;
use crate::{help, help as h};
use egui;
use sqyre_domain::CoordinateRef;
use sqyre_persist::CatalogView;
use sqyre_validate::EntryValidation;

/// Kind glyph is the pick button; value sits beside it. Returns true on pick.
pub(super) fn picker_display_row(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    help_text: &str,
    display: &str,
) -> bool {
    let mut clicked = false;
    let tip = format!("Pick {label}…");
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
    kind: PreviewKind,
) {
    if coord.is_empty() {
        return;
    }
    let mut force = false;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new("Preview").strong());
        if ui
            .add(crate::widgets::Button::icon("↻", "Refresh"))
            .clicked()
        {
            force = true;
        }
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
            label: "Point",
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
    paint: &mut CatalogPaint<'_>,
    area: &mut CoordinateRef,
    picker: &mut ActivePicker,
) {
    coord_picker_row(
        ui,
        CoordRow {
            icon: crate::icons::SEARCH_AREA,
            label: "Search area",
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
            label: "Cells",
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
    pub label: &'static str,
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
        label,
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
        ui.visuals().text_color()
    };
    let pick_tip = format!("Pick {label}…");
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
    match kind {
        CoordKind::Point => EntryValidation {
            error: "set a point before saving".into(),
            warning: String::new(),
        },
        CoordKind::SearchArea => EntryValidation {
            warning: "set a search area".into(),
            error: String::new(),
        },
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
    let preview_kind = match kind {
        CoordKind::Point => PreviewKind::Point,
        CoordKind::SearchArea => PreviewKind::SearchArea,
    };
    previews.show_for_coordinate_ref(ui, response, catalog, coord, preview_kind, help);
}
