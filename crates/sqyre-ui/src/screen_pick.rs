//! Picking a point or search area on a still of another app (Android stand-in
//! for the desktop screen grab), plus the app dropdown used when no still has
//! been saved yet.
//!
//! The host owns capture, the still's texture and the selection; these
//! painters report what the user chose.

use crate::help::chrome as ht;
use crate::theme::{self, RADIUS_MD, RADIUS_SM, STROKE_FOCUS, STROKE_HAIRLINE};
use egui::{Color32, Order, Pos2, Rect, TextureHandle};

/// Layer id of the full-screen still.
pub const LAYER: &str = "sqyre_screen_pick";
const BAR: &str = "sqyre_screen_pick_bar";
const MARGIN: f32 = 12.0;
const BAR_PAD: i8 = 4;

/// Loupe edge length (tool policy — not a spacing-scale step).
pub(crate) const LOUPE_SIDE: f32 = 128.0;
/// Magnification inside the loupe (tool policy).
pub(crate) const LOUPE_ZOOM: f32 = 4.0;
/// Crosshair / loupe-flip radius (`8.0` + `2.0`).
pub(crate) const RING_RADIUS: f32 = 8.0 + 2.0;
/// Loupe frame corner radius (`radius-sm`).
pub(crate) const LOUPE_CORNER: f32 = RADIUS_SM as f32;
/// Loupe accent stroke width (`stroke-focus`: glass frame).
pub(crate) const LOUPE_STROKE: f32 = STROKE_FOCUS;
/// Underlay outline weight outside the accent hairline.
pub(crate) const OUTLINE_UNDERLAY: f32 = 2.0 + STROKE_HAIRLINE;

/// Sentence above the app dropdown.
pub const CHOOSE_HEADING: &str = "Choose an app to take a screenshot of";

/// Status line while a still is being taken. `name` is an app name or
/// "the previous app".
pub fn taking_picture_of(name: &str) -> String {
    format!("Taking a picture of {name}…")
}

/// What is being recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickMode {
    Point,
    Area,
}

/// What is placed on the still, in display pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Selection {
    Point(Pos2),
    /// Drag start and current corner; `None` until the first drag.
    Area(Option<(Pos2, Pos2)>),
}

impl Selection {
    /// Point mode starts centered; area mode starts empty.
    pub fn new(mode: PickMode, size: egui::Vec2) -> Self {
        match mode {
            PickMode::Point => Self::Point((size / 2.0).to_pos2()),
            PickMode::Area => Self::Area(None),
        }
    }

    /// Where the loupe magnifies: the point, or the corner being dragged.
    fn focus(&self) -> Option<Pos2> {
        match self {
            Self::Point(p) => Some(*p),
            Self::Area(area) => area.map(|(_, corner)| corner),
        }
    }

    /// A point always saves; an area needs a nonzero width and height.
    pub(crate) fn can_save(&self) -> bool {
        match self {
            Self::Point(_) => true,
            Self::Area(area) => area.is_some_and(|(a, b)| {
                let (a, b) = (round(a), round(b));
                a.0 != b.0 && a.1 != b.1
            }),
        }
    }
}

/// Whole display pixel for `p`.
pub fn round(p: Pos2) -> (i32, i32) {
    (p.x.round() as i32, p.y.round() as i32)
}

/// What the user chose this frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickChoice {
    None,
    Save,
    Cancel,
    /// Take a new still of the previous app.
    Retake,
    /// An app was picked from the dropdown.
    Shot,
}

/// Bar while a still is being taken.
pub fn paint_capturing(ctx: &egui::Context, of: &str) -> PickChoice {
    paint_bar(ctx, |ui| {
        ui.horizontal(|ui| {
            crate::widgets::brand_spinner(ui);
            ui.label(taking_picture_of(of));
        });
        cancel_row(ui)
    })
}

/// Bar after a failed capture.
pub fn paint_failed(ctx: &egui::Context, message: &str) -> PickChoice {
    paint_bar(ctx, |ui| {
        crate::widgets::status_icon(ui, crate::widgets::Severity::Error, message);
        let mut choice = cancel_row(ui);
        if ui.add(crate::widgets::Button::text("Try again")).clicked() {
            choice = PickChoice::Retake;
        }
        choice
    })
}

/// Bar with the app dropdown. `app_list` paints it and returns whether an app
/// was picked (reported as [`PickChoice::Shot`]).
pub fn paint_choose(
    ctx: &egui::Context,
    notice: &str,
    app_list: impl FnOnce(&mut egui::Ui) -> bool,
) -> PickChoice {
    paint_bar(ctx, |ui| {
        ui.label(egui::RichText::new(CHOOSE_HEADING).strong());
        if !notice.is_empty() {
            ui.colored_label(theme::tokens().danger, notice);
        }
        let picked = app_list(ui);
        let choice = cancel_row(ui);
        if picked {
            PickChoice::Shot
        } else {
            choice
        }
    })
}

/// Full-screen still with the selection, loupe and the Save / Retake bar.
/// `size` is the still in display pixels.
pub fn paint_pick(
    ctx: &egui::Context,
    texture: &TextureHandle,
    size: egui::Vec2,
    selection: &mut Selection,
) -> PickChoice {
    let viewport = ctx.viewport_rect();
    egui::Area::new(egui::Id::new(LAYER))
        .order(Order::Foreground)
        .fixed_pos(viewport.min)
        .constrain(false)
        .show(ctx, |ui| {
            let (rect, resp) =
                ui.allocate_exact_size(viewport.size(), egui::Sense::click_and_drag());
            let image = fit(size, rect);
            let px_per_point = size.x / image.width().max(1.0);
            let max = (size - egui::Vec2::splat(1.0)).to_pos2();
            let to_px =
                |pos: Pos2| (Pos2::ZERO + (pos - image.min) * px_per_point).clamp(Pos2::ZERO, max);
            match selection {
                Selection::Point(point) => {
                    if resp.dragged() {
                        *point += resp.drag_delta() * px_per_point;
                    } else if resp.clicked() {
                        if let Some(pos) = resp.interact_pointer_pos() {
                            *point = to_px(pos);
                        }
                    }
                    *point = point.clamp(Pos2::ZERO, max);
                }
                Selection::Area(area) => {
                    if resp.drag_started() {
                        if let Some(start) = ui.input(|i| i.pointer.press_origin()) {
                            let start = to_px(start);
                            *area = Some((start, start));
                        }
                    }
                    if resp.dragged() {
                        if let (Some((_, corner)), Some(pos)) =
                            (area.as_mut(), resp.interact_pointer_pos())
                        {
                            *corner = to_px(pos);
                        }
                    }
                }
            }
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(
                    egui::WidgetType::Other,
                    true,
                    match selection {
                        Selection::Point(_) => "Screen to pick a point on",
                        Selection::Area(_) => "Screen to draw a search area on",
                    },
                )
            });

            let painter = ui.painter();
            painter.rect_filled(rect, 0.0, theme::tokens().capture_underlay);
            painter.image(texture.id(), image, unit_uv(), Color32::WHITE);
            let to_screen = |p: Pos2| image.min + p.to_vec2() / px_per_point;
            match selection {
                Selection::Point(point) => paint_crosshair(painter, image, to_screen(*point)),
                Selection::Area(Some((a, b))) => {
                    paint_area(painter, Rect::from_two_pos(to_screen(*a), to_screen(*b)));
                }
                Selection::Area(None) => {}
            }
            if let Some(focus) = selection.focus() {
                paint_loupe(
                    ctx,
                    painter,
                    texture,
                    size,
                    px_per_point,
                    focus,
                    to_screen(focus),
                );
            }
        });

    let (hint, coords) = match selection {
        Selection::Point(p) => {
            let (x, y) = round(*p);
            (
                "Tap to place the point. Drag to fine-tune it.",
                format!("X: {x}, Y: {y}"),
            )
        }
        Selection::Area(area) => (
            "Drag from one corner of the area to the opposite corner.",
            match area {
                Some((a, b)) => {
                    let ((ax, ay), (bx, by)) = (round(*a), round(*b));
                    format!(
                        "({}, {}) – ({}, {})",
                        ax.min(bx),
                        ay.min(by),
                        ax.max(bx),
                        ay.max(by)
                    )
                }
                None => "No area drawn yet".to_string(),
            },
        ),
    };
    let can_save = selection.can_save();
    paint_bar(ctx, |ui| {
        ui.label(egui::RichText::new("Screen of the previous app").strong());
        ui.label(hint);
        ui.weak(coords);
        let mut choice = PickChoice::None;
        ui.horizontal(|ui| {
            if ui
                .add(crate::widgets::Button::text("Retake").tip(ht::PICK_RETAKE_APP))
                .clicked()
            {
                choice = PickChoice::Retake;
            }
            match crate::widgets::save_row(ui, can_save) {
                crate::widgets::ConfirmCancel::Confirm => choice = PickChoice::Save,
                crate::widgets::ConfirmCancel::Cancel => choice = PickChoice::Cancel,
                crate::widgets::ConfirmCancel::None => {}
            }
        });
        choice
    })
}

/// Where the app list is.
#[derive(Debug, Clone, Copy)]
pub enum AppListView<'a> {
    Loading,
    Failed(&'a str),
    /// Option labels, one per app.
    Ready(&'a [String]),
}

/// What the app dropdown reported.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AppListOut {
    /// The selection changed to a new option.
    pub picked: bool,
    /// "Try again" after a failed load.
    pub retry: bool,
}

/// Searchable app dropdown (or its loading / failed / empty state).
/// `selected` holds the chosen option label.
pub fn paint_app_list(
    ui: &mut egui::Ui,
    view: AppListView<'_>,
    selected: &mut String,
    id_salt: &str,
    width: Option<f32>,
) -> AppListOut {
    let mut out = AppListOut::default();
    match view {
        AppListView::Loading => {
            crate::widgets::loading_line(ui, "Loading apps…");
        }
        AppListView::Failed(message) => {
            ui.colored_label(theme::tokens().danger, message);
            out.retry = ui.add(crate::widgets::Button::text("Try again")).clicked();
        }
        AppListView::Ready([]) => {
            crate::widgets::empty_state(ui, "No other apps to open", None, None, None);
        }
        AppListView::Ready(options) => {
            use crate::widgets::fields::searchable::{searchable_combo, SearchableComboOpts};
            out.picked = searchable_combo(
                ui,
                id_salt,
                selected,
                SearchableComboOpts {
                    options,
                    empty_text: "Choose an app",
                    none_label: None,
                    width,
                    on_option_hover: None,
                    option_icon: None,
                    closed_icon: false,
                    option_label: None,
                },
            )
            .on_hover_text(ht::PICK_CHOOSE_APP)
            .changed();
        }
    }
    out
}

/// Status above the dropdown: plain while a picture is being taken, red after
/// a failure, nothing when `status` is empty.
pub fn paint_shot_status(ui: &mut egui::Ui, taking: bool, status: &str) {
    if taking {
        ui.label(status);
    } else if !status.is_empty() {
        ui.colored_label(theme::tokens().danger, status);
    }
}

/// Preview-sized panel in place of a missing still; `add` paints the heading /
/// status and dropdown with the combo width it gets.
pub fn paint_shot_panel(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui, f32)) -> Rect {
    let desired = crate::preview_tooltip::panel_viewport_size(ui);
    let (rect, _) = ui.allocate_exact_size(desired, egui::Sense::hover());
    ui.painter()
        .rect_filled(rect, theme::RADIUS_SM, theme::tokens().canvas_raised);
    let body = rect.shrink(12.0);
    let combo_w = (body.width() - 8.0).clamp(120.0, 360.0);
    ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
        ui.set_max_width(combo_w);
        add(ui, combo_w);
    });
    crate::data_editor::preview::paint_preview_frame(ui.painter(), rect);
    rect
}

/// Panel along the bottom of the safe area. Tooltip order keeps it above the still,
/// which moves to the top of its own order whenever it is touched.
fn paint_bar(ctx: &egui::Context, add: impl FnOnce(&mut egui::Ui) -> PickChoice) -> PickChoice {
    let content = ctx.content_rect();
    let width = (content.width() - MARGIN * 2.0).max(1.0);
    egui::Area::new(egui::Id::new(BAR))
        .order(Order::Tooltip)
        .pivot(egui::Align2::CENTER_BOTTOM)
        .fixed_pos(egui::pos2(content.center().x, content.bottom() - MARGIN))
        .show(ctx, |ui| {
            egui::Frame::NONE
                .fill(theme::tokens().overlay_panel)
                .stroke(egui::Stroke::new(STROKE_HAIRLINE, theme::tokens().accent))
                .corner_radius(egui::CornerRadius::same(RADIUS_MD))
                .show(ui, |ui| {
                    ui.set_width(
                        (width - f32::from(BAR_PAD) * 2.0 - STROKE_HAIRLINE * 2.0).max(1.0),
                    );
                    add(ui)
                })
                .inner
        })
        .inner
}

/// Esc is the cancel — the pick already tells the user (record floater tip /
/// capture hint) and the bar has no window chrome to repeat it on.
fn cancel_row(ui: &mut egui::Ui) -> PickChoice {
    if crate::widgets::consume_escape(ui) {
        PickChoice::Cancel
    } else {
        PickChoice::None
    }
}

/// Largest rect with the frame's aspect ratio centered in `area`.
fn fit(size: egui::Vec2, area: Rect) -> Rect {
    let scale = (area.width() / size.x.max(1.0)).min(area.height() / size.y.max(1.0));
    Rect::from_center_size(area.center(), size * scale)
}

fn unit_uv() -> Rect {
    Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0))
}

fn outline_strokes() -> [egui::Stroke; 2] {
    [
        egui::Stroke::new(OUTLINE_UNDERLAY, theme::tokens().capture_underlay),
        egui::Stroke::new(STROKE_HAIRLINE, theme::tokens().accent),
    ]
}

fn paint_crosshair(painter: &egui::Painter, image: Rect, at: Pos2) {
    for stroke in outline_strokes() {
        painter.hline(image.x_range(), at.y, stroke);
        painter.vline(at.x, image.y_range(), stroke);
        painter.circle_stroke(at, RING_RADIUS, stroke);
    }
}

fn paint_area(painter: &egui::Painter, area: Rect) {
    painter.rect_filled(area, 0.0, theme::tokens().accent_selected);
    for stroke in outline_strokes() {
        painter.rect_stroke(area, 0.0, stroke, egui::StrokeKind::Middle);
    }
}

/// Magnified view around `point`, in the top corner away from it.
fn paint_loupe(
    ctx: &egui::Context,
    painter: &egui::Painter,
    texture: &TextureHandle,
    size: egui::Vec2,
    px_per_point: f32,
    point: Pos2,
    at: Pos2,
) {
    let content = ctx.content_rect().shrink(MARGIN);
    let side = egui::Vec2::splat(LOUPE_SIDE);
    let left = Rect::from_min_size(content.min, side);
    let loupe = if left.expand(RING_RADIUS).contains(at) {
        Rect::from_min_size(
            egui::pos2(content.right() - LOUPE_SIDE, content.top()),
            side,
        )
    } else {
        left
    };
    let span = LOUPE_SIDE / LOUPE_ZOOM * px_per_point;
    let uv = Rect::from_center_size(
        egui::pos2(point.x / size.x, point.y / size.y),
        egui::vec2(span / size.x, span / size.y),
    );
    painter.rect_filled(loupe, LOUPE_CORNER, theme::tokens().capture_underlay);
    painter.image(texture.id(), loupe, uv, Color32::WHITE);
    paint_crosshair(painter, loupe, loupe.center());
    painter.rect_stroke(
        loupe,
        LOUPE_CORNER,
        egui::Stroke::new(LOUPE_STROKE, theme::tokens().accent),
        egui::StrokeKind::Outside,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loupe_chrome_uses_theme_scales() {
        assert_eq!(RING_RADIUS, 8.0 + 2.0);
        assert_eq!(LOUPE_CORNER, 4.0);
        assert_eq!(LOUPE_STROKE, 2.0);
        assert_eq!(OUTLINE_UNDERLAY, 3.0);
        // Tool policy — intentionally off the 2/4/8/12 spacing ladder.
        assert_eq!(LOUPE_SIDE, 128.0);
        assert_eq!(LOUPE_ZOOM, 4.0);
    }

    #[test]
    fn status_names_the_app() {
        assert_eq!(taking_picture_of("Maps"), "Taking a picture of Maps…");
    }

    #[test]
    fn area_saves_only_with_width_and_height() {
        let size = egui::vec2(100.0, 100.0);
        assert!(Selection::new(PickMode::Point, size).can_save());
        assert!(!Selection::new(PickMode::Area, size).can_save());
        let flat = Selection::Area(Some((egui::pos2(1.0, 5.0), egui::pos2(40.0, 5.2))));
        assert!(!flat.can_save());
        let area = Selection::Area(Some((egui::pos2(1.0, 5.0), egui::pos2(40.0, 30.0))));
        assert!(area.can_save());
    }

    /// A tap on the still moves the point there (still 200×100 px drawn at
    /// 2 points per pixel fills a 400×200 window).
    #[test]
    fn tapping_the_still_places_the_point() {
        let ctx = egui::Context::default();
        let screen = Rect::from_min_size(Pos2::ZERO, egui::vec2(400.0, 200.0));
        let size = egui::vec2(200.0, 100.0);
        let texture = ctx.load_texture(
            "still",
            egui::ColorImage::filled([200, 100], Color32::GRAY),
            egui::TextureOptions::LINEAR,
        );
        let mut selection = Selection::new(PickMode::Point, size);
        let at = egui::pos2(300.0, 50.0);
        // Areas ignore input until they have been on screen.
        let frames = [
            Vec::new(),
            Vec::new(),
            vec![egui::Event::PointerMoved(at)],
            vec![egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }],
            vec![egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }],
        ];
        for events in frames {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                events,
                ..Default::default()
            };
            ctx.run_ui(input, |ui| {
                paint_pick(ui.ctx(), &texture, size, &mut selection);
            })
            .drop_without_applying_deltas();
        }
        assert_eq!(selection, Selection::Point(egui::pos2(150.0, 25.0)));
    }
}
