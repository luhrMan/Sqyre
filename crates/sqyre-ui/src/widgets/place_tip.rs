//! The picture a tooltip shows of a point or search area: its saved
//! example image, or the screen close up around it, as its form draws it
//! (`data-editor-forms.md`, Previews of places).

use sqyre_domain::{kind, AreaTarget, CellSelection, CoordRef, PointTarget, ProgramEntityKind};

use super::coord::{
    close_up, marker_shows, paint_area, paint_close_up, paint_point, size_of, AreaDrawn, Edges,
    MonitorLook, RecordedOn,
};
use super::image_view::{fit_scale, paint_hover_texture, ImageKind};
use crate::intent::Intent;
use crate::view::{Rest, ViewCx};

/// A reference to a point or a search area, for the picture in the
/// tooltip of what names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlaceRef {
    Point(CoordRef<kind::Point>),
    Area(CoordRef<kind::SearchArea>),
}

impl PlaceRef {
    /// The place of `kind` that `wire` names; none for a kind that is no
    /// place.
    pub fn parse(kind: ProgramEntityKind, wire: &str) -> Option<Self> {
        match kind {
            ProgramEntityKind::Point => Some(Self::Point(CoordRef::parse(wire))),
            ProgramEntityKind::SearchArea => Some(Self::Area(CoordRef::parse(wire))),
            ProgramEntityKind::Item
            | ProgramEntityKind::Mask
            | ProgramEntityKind::Atlas
            | ProgramEntityKind::OverlayButton => None,
        }
    }

    /// Where it was recorded; `None` for a variable, or a place that is
    /// not known or has an expression for a coordinate.
    fn recorded(&self, cx: &dyn ViewCx) -> Option<Recorded> {
        match self {
            Self::Point(CoordRef::Entity(PointTarget::Cell { area, cells })) => {
                let target = AreaTarget {
                    area: area.clone(),
                    cells: Some(cells.clone()),
                };
                Self::Area(CoordRef::Entity(target)).recorded(cx)
            }
            Self::Point(point) => {
                let geometry = cx.point_geometry(point)?;
                Some(Recorded {
                    on: RecordedOn {
                        monitor: geometry.monitor,
                        monitor_size: geometry.monitor_size,
                        scale: geometry.scale,
                    },
                    mark: Mark::Point(geometry.point),
                })
            }
            Self::Area(area) => {
                let geometry = cx.area_geometry(area)?;
                let cells = match area {
                    CoordRef::Entity(target) => target.cells.clone(),
                    CoordRef::Unset | CoordRef::Var(_) | CoordRef::Malformed(_) => None,
                };
                Some(Recorded {
                    on: RecordedOn {
                        monitor: geometry.monitor,
                        monitor_size: geometry.monitor_size,
                        scale: geometry.scale,
                    },
                    mark: Mark::Area {
                        rect: geometry.rect,
                        grid: geometry.grid,
                        cells,
                        image: geometry.image,
                    },
                })
            }
        }
    }
}

struct Recorded {
    on: RecordedOn,
    mark: Mark,
}

enum Mark {
    Point((i32, i32)),
    Area {
        rect: Edges,
        grid: (u32, u32),
        cells: Option<CellSelection>,
        image: Option<std::sync::Arc<[u8]>>,
    },
}

/// One place with what there is to picture it.
struct Pictured {
    recorded: Recorded,
    /// A search area's saved example image, when it decodes.
    image: Option<egui::TextureHandle>,
    look: MonitorLook,
}

impl Pictured {
    /// The saved image, when it says it all: chosen cells are drawn over
    /// the close-up instead.
    fn whole_image(&self) -> Option<&egui::TextureHandle> {
        let whole = matches!(self.recorded.mark, Mark::Area { cells: None, .. });
        self.image.as_ref().filter(|_| whole)
    }

    /// Its picture, no higher than `height`, and its size or place in words.
    fn show(&self, ui: &mut egui::Ui, rest: &mut Rest<'_>, height: f32) {
        let mut max = ImageKind::Screen.hover_box();
        max.y = max.y.min(height);
        crate::layout::centred_row(ui, |ui| {
            if let Some(tex) = self.whole_image() {
                let [w, h] = tex.resolution();
                paint_hover_texture(ui, rest.textures, rest.theme, tex, max);
                ui.label(format!("{w}×{h} px"));
                return;
            }
            let Recorded { on, mark } = &self.recorded;
            let place = match mark {
                Mark::Point((x, y)) => (*x, *y, *x, *y),
                Mark::Area { rect, .. } => *rect,
            };
            let shown = close_up(place, on.monitor_size);
            let size = size_of(shown);
            let width = max.x.min(ui.available_width());
            let size = size * fit_scale(size.x, size.y, width, max.y);
            let (canvas, response) = ui.allocate_exact_size(size, egui::Sense::hover());
            let screen = self.look.picture.as_ref();
            let (map, painter) =
                paint_close_up(ui, rest.textures, rest.theme, canvas, shown, *on, screen);
            let marked = marker_shows(ui.ctx(), response.id, place);
            match mark {
                Mark::Point(point) => {
                    if marked {
                        paint_point(&painter, rest.theme, &map, *point);
                    }
                    ui.label(format!("{}, {}", point.0, point.1));
                }
                Mark::Area {
                    rect, grid, cells, ..
                } => {
                    let area = AreaDrawn {
                        rect: *rect,
                        grid: *grid,
                        cells: cells.as_ref(),
                        image: self.image.as_ref(),
                        boxed: marked,
                    };
                    paint_area(&painter, rest.theme, &map, &area, screen.is_some());
                    let (left, top, right, bottom) = *rect;
                    let across = i64::from(right) - i64::from(left);
                    let down = i64::from(bottom) - i64::from(top);
                    ui.label(format!("{across}×{down} px"));
                }
            }
        });
        if let (None, None, Some(error)) =
            (self.whole_image(), &self.look.picture, &self.look.error)
        {
            ui.label(error);
        }
    }
}

/// The places a tooltip pictures: those with a recorded place.
pub(crate) struct PlacePictures(Vec<Pictured>);

impl PlacePictures {
    /// Those of `places`. A monitor there is no look at yet is asked for,
    /// when a picture needs it.
    pub(crate) fn of(ctx: &egui::Context, rest: &mut Rest<'_>, places: &[PlaceRef]) -> Self {
        let mut pictures = Vec::new();
        for recorded in places.iter().filter_map(|place| place.recorded(rest.cx)) {
            let image = match &recorded.mark {
                Mark::Area {
                    image: Some(bytes), ..
                } => rest.textures.bytes(ctx, "search-area", bytes),
                Mark::Area { image: None, .. } | Mark::Point(_) => None,
            };
            let monitor = recorded.on.monitor;
            let look = rest.cx.monitor_look(monitor);
            let unseen = look.is_none();
            let pictured = Pictured {
                recorded,
                image,
                look: look.unwrap_or_default(),
            };
            if unseen && pictured.whole_image().is_none() {
                rest.intents.push(Intent::Look(monitor));
            }
            pictures.push(pictured);
        }
        Self(pictures)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Show them under each other, together no higher than one screen
    /// picture.
    pub(crate) fn show(&self, ui: &mut egui::Ui, rest: &mut Rest<'_>) {
        let share = ImageKind::Screen.hover_box().y / self.0.len() as f32;
        for pictured in &self.0 {
            pictured.show(ui, rest, share);
        }
    }
}

/// The tooltip of what names `place`: its picture. Whether there is one.
pub(crate) fn place_tip(
    ui: &mut egui::Ui,
    rest: &mut Rest<'_>,
    anchor: &egui::Response,
    place: Option<&PlaceRef>,
) -> bool {
    let Some(place) = place.filter(|_| anchor.contains_pointer()) else {
        return false;
    };
    let pictures = PlacePictures::of(ui.ctx(), rest, std::slice::from_ref(place));
    if pictures.is_empty() {
        return false;
    }
    crate::surface::Surface::tooltip(anchor).show(ui, |ui| pictures.show(ui, rest));
    true
}

/// The tooltip of a picker's `option`: its place's picture, else its saved
/// images (`lists.md`).
pub(crate) fn option_tip(
    ui: &mut egui::Ui,
    rest: &mut Rest<'_>,
    anchor: &egui::Response,
    option: &crate::RefOption,
) {
    if !place_tip(ui, rest, anchor, option.place.as_ref()) {
        super::icon_grid::image_tip(
            ui,
            rest.textures,
            rest.theme,
            anchor,
            None,
            &option.images,
            option.image_kind,
        );
    }
}
