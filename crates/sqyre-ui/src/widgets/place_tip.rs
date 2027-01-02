//! The picture a tooltip shows of a point, search area or mouse path: its
//! saved example image, the screen close up around it, or its line, as its
//! form draws it
//! (`data-editor-forms.md`, Previews of places).

use std::sync::Arc;

use sqyre_domain::{
    kind, AreaTarget, CellSelection, CoordRef, PathStep, PointTarget, ProgramEntityKind,
};

use super::coord::{
    close_up, look_at, marker_shows, paint_area, paint_close_up, paint_dot, paint_point, size_of,
    AreaDrawn, Edges, MonitorLook, PointGeometry, RecordedOn,
};
use super::drawn::Points;
use super::image_view::{allocate_fitted, paint_hover_texture, saved_image_row, ImageKind};
use super::path_picture::{paint_path, show_path};
use crate::intent::Intent;
use crate::view::{FrameCx, Rest};

/// A place on a monitor, or a way over it, for the picture in the tooltip of
/// what names it and its outline on the desktop.
#[derive(Clone, Debug, PartialEq)]
pub enum PlaceRef {
    Point(CoordRef<kind::Point>),
    Area(CoordRef<kind::SearchArea>),
    /// A point that is not saved, in the pixels of its monitor now.
    Spot(PointGeometry),
    /// It has a drawing, but is nowhere by itself.
    Path(CoordRef<kind::MousePath>),
}

impl PlaceRef {
    /// The place of `kind` that `wire` names; none for a kind that is no
    /// place.
    pub fn parse(kind: ProgramEntityKind, wire: &str) -> Option<Self> {
        match kind {
            ProgramEntityKind::Point => Some(Self::Point(CoordRef::parse(wire))),
            ProgramEntityKind::SearchArea => Some(Self::Area(CoordRef::parse(wire))),
            ProgramEntityKind::MousePath => Some(Self::Path(CoordRef::parse(wire))),
            ProgramEntityKind::Item
            | ProgramEntityKind::Mask
            | ProgramEntityKind::Atlas
            | ProgramEntityKind::OverlayButton => None,
        }
    }

    /// Where it was recorded; `None` for a variable, or a place that is
    /// not known or has an expression for a coordinate, and for a path.
    fn recorded(&self, cx: &FrameCx) -> Option<Recorded> {
        match self {
            Self::Point(CoordRef::Entity(PointTarget::Cell { area, cells })) => {
                let target = AreaTarget {
                    area: area.clone(),
                    cells: Some(cells.clone()),
                };
                Self::Area(CoordRef::Entity(target)).recorded(cx)
            }
            Self::Point(point) => Some(cx.point_geometry(point)?.into()),
            Self::Spot(spot) => Some((*spot).into()),
            Self::Path(_) => None,
            Self::Area(area) => {
                let geometry = cx.area_geometry(area)?;
                let cells = match area {
                    CoordRef::Entity(target) => target.cells.clone(),
                    CoordRef::Unset | CoordRef::Var(_) | CoordRef::Malformed(_) => None,
                };
                Some(Recorded {
                    on: geometry.on,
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

/// The steps of `place`, when it is a mouse path that has some.
fn steps_of(cx: &FrameCx, place: &PlaceRef) -> Option<Arc<[PathStep]>> {
    match place {
        PlaceRef::Path(path) => cx.path_steps(path),
        PlaceRef::Point(_) | PlaceRef::Area(_) | PlaceRef::Spot(_) => None,
    }
}

struct Recorded {
    on: RecordedOn,
    mark: Mark,
}

impl From<PointGeometry> for Recorded {
    fn from(PointGeometry { on, point }: PointGeometry) -> Self {
        Self {
            on,
            mark: Mark::Point(point),
        }
    }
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
    /// None while it needs none, or there is none.
    look: Option<MonitorLook>,
}

impl Pictured {
    /// The saved image, when it says it all: chosen cells are drawn over
    /// the close-up instead.
    fn whole_image(&self) -> Option<&egui::TextureHandle> {
        let whole = matches!(self.recorded.mark, Mark::Area { cells: None, .. });
        self.image.as_ref().filter(|_| whole)
    }

    /// Its picture, no larger than `max`, and where `worded` its size or
    /// place in words.
    fn show(&self, ui: &mut egui::Ui, rest: &mut Rest<'_>, max: egui::Vec2, worded: bool) {
        if let Some(tex) = self.whole_image() {
            let edge = ImageKind::Screen.edge();
            if worded {
                saved_image_row(ui, rest.textures, rest.theme, tex, max, edge);
            } else {
                paint_hover_texture(ui, rest.textures, rest.theme, tex, max, edge);
            }
            return;
        }
        crate::layout::centred_row(ui, |ui| {
            let Recorded { on, mark } = &self.recorded;
            let place = match mark {
                Mark::Point((x, y)) => (*x, *y, *x, *y),
                Mark::Area { rect, .. } => *rect,
            };
            let shown = close_up(place, on.monitor_size);
            let (canvas, response) = allocate_fitted(ui, size_of(shown), max);
            let look = self.look.as_ref();
            let screen = look.and_then(|look| look.picture.as_ref());
            let (map, painter, _) =
                paint_close_up(ui, rest.textures, rest.theme, canvas, shown, *on, screen);
            if look.is_some_and(MonitorLook::under_way) {
                // In the picture's corner, so the tooltip keeps its size.
                let side = Points::from(sqyre_theme::Size::Icon).get();
                let corner = egui::Rect::from_min_size(canvas.min, egui::Vec2::splat(side));
                super::spinner::spin_in(ui, rest.textures, rest.theme, corner);
            }
            let marked = marker_shows(ui.ctx(), rest.cx, response.id, place);
            match mark {
                Mark::Point(point) => {
                    if marked {
                        paint_point(&painter, rest.theme, &map, *point);
                    }
                    if worded {
                        ui.label(format!("{}, {}", point.0, point.1));
                    }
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
                    if worded {
                        let (left, top, right, bottom) = *rect;
                        let across = i64::from(right) - i64::from(left);
                        let down = i64::from(bottom) - i64::from(top);
                        ui.label(format!("{across}×{down} px"));
                    }
                }
            }
        });
        if let Some(MonitorLook {
            picture: None,
            error: Some(error),
        }) = &self.look
        {
            ui.label(error);
        }
    }
}

/// The small picture a row of a point, search area or mouse path leads with:
/// its whole monitor, and the place marked on it, or the path's line
/// (`lists.md`).
pub(crate) struct PlaceIcon(Drawn);

enum Drawn {
    Recorded(Recorded),
    Path(Arc<[PathStep]>),
}

impl PlaceIcon {
    /// The icon of `place`, when it has a recorded place or steps.
    pub(crate) fn of(cx: &FrameCx, place: &PlaceRef) -> Option<Self> {
        let path = steps_of(cx, place).map(Drawn::Path);
        let drawn = path.or_else(|| place.recorded(cx).map(Drawn::Recorded));
        drawn.map(Self)
    }

    /// Paint it fitted into `rect`.
    pub(crate) fn paint(&self, ui: &egui::Ui, rest: &mut Rest<'_>, rect: egui::Rect) {
        let Recorded { on, mark } = match &self.0 {
            Drawn::Recorded(recorded) => recorded,
            Drawn::Path(steps) => {
                paint_path(ui.painter(), rest.theme, rect, steps);
                return;
            }
        };
        let (width, height) = on.monitor_size;
        let whole = (0, 0, width as i32, height as i32);
        let (map, painter, _) =
            paint_close_up(ui, rest.textures, rest.theme, rect, whole, *on, None);
        match mark {
            Mark::Point(point) => paint_dot(&painter, rest.theme, &map, *point),
            Mark::Area {
                rect, grid, cells, ..
            } => {
                // A grid that picks no cells would only blur so small.
                let grid = if cells.is_some() { *grid } else { (1, 1) };
                let area = AreaDrawn {
                    rect: *rect,
                    grid,
                    cells: cells.as_ref(),
                    image: None,
                    boxed: true,
                };
                paint_area(&painter, rest.theme, &map, &area, false);
            }
        }
    }
}

/// One picture of a tooltip.
enum PlacePicture {
    Place(Pictured),
    Path(Arc<[PathStep]>),
}

/// The places a tooltip pictures: those with a recorded place, or steps.
pub(crate) struct PlacePictures(Vec<PlacePicture>);

impl PlacePictures {
    /// Those of `places`. A monitor there is no look at yet is asked for,
    /// when a picture needs it.
    pub(crate) fn of(ctx: &egui::Context, rest: &mut Rest<'_>, places: &[PlaceRef]) -> Self {
        let cx = rest.cx;
        let mut pictures = Vec::new();
        for place in places {
            if let Some(steps) = steps_of(cx, place) {
                pictures.push(PlacePicture::Path(steps));
                continue;
            }
            let Some(recorded) = place.recorded(cx) else {
                continue;
            };
            let image = match &recorded.mark {
                Mark::Area {
                    image: Some(bytes), ..
                } => rest.textures.bytes(ctx, "search-area", bytes),
                Mark::Area { image: None, .. } | Mark::Point(_) => None,
            };
            let monitor = recorded.on.monitor;
            let mut pictured = Pictured {
                recorded,
                image,
                look: None,
            };
            if pictured.whole_image().is_none() {
                pictured.look = look_at(rest, monitor);
            }
            pictures.push(PlacePicture::Place(pictured));
        }
        Self(pictures)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Show them under each other, together no higher than one screen
    /// picture.
    pub(crate) fn show(&self, ui: &mut egui::Ui, rest: &mut Rest<'_>) {
        let max = ImageKind::Screen.hover_share(ui, self.0.len());
        self.show_each(ui, rest, max, true);
    }

    /// Show them in an action's tooltip: smaller, and without their sizes
    /// and places in words.
    pub(crate) fn show_small(&self, ui: &mut egui::Ui, rest: &mut Rest<'_>) {
        let max = ImageKind::Screen.small_hover_share(ui, self.0.len());
        self.show_each(ui, rest, max, false);
    }

    fn show_each(&self, ui: &mut egui::Ui, rest: &mut Rest<'_>, max: egui::Vec2, worded: bool) {
        for pictured in &self.0 {
            match pictured {
                PlacePicture::Place(place) => place.show(ui, rest, max, worded),
                PlacePicture::Path(steps) => show_path(ui, rest.theme, steps, max, worded),
            }
        }
    }
}

/// What names `place`, a widget or a row of them, is under the pointer:
/// the place is marked on the desktop and its tooltip pictures it. Whether
/// there is a picture.
pub(crate) fn place_tip(
    ui: &mut egui::Ui,
    rest: &mut Rest<'_>,
    anchor: &egui::Response,
    place: Option<&PlaceRef>,
) -> bool {
    if let Some(place) = place.filter(|_| crate::layout::pointer_on(anchor)) {
        rest.intents.push(Intent::Preview(place.clone()));
    }
    picture_tip(ui, rest, anchor, place)
}

/// The tooltip of [`place_tip`] alone, for what the app marks itself: a
/// list row's entity, where its open form has it.
pub(crate) fn picture_tip(
    ui: &mut egui::Ui,
    rest: &mut Rest<'_>,
    anchor: &egui::Response,
    place: Option<&PlaceRef>,
) -> bool {
    let Some(place) = place.filter(|_| crate::layout::pointer_on(anchor)) else {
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
        let images = option.shown_images();
        super::icon_grid::named_image_tip(
            ui,
            rest.textures,
            rest.theme,
            anchor,
            (option.icon_only, option.label.as_str()),
            &images,
            option.image_kind,
        );
    }
}
