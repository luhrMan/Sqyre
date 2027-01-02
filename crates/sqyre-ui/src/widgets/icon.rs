//! Action icons: Phosphor glyphs for most action types, and the
//! hand-painted three (image-search lens, mouse drag, grid) plus the
//! mouse-button and keycap forms, painted through one `Pen` path
//! (decision 3: measured at ~70 lines, with no Phosphor equivalents
//! for the picture-frame lens or the motion-trail mouse).

use sqyre_domain::{ActionType, MouseButton};

use super::drawn::{Pen, Points};

/// What an action row or a button leads with: a font glyph or a
/// painted form. Every button requires one (`ShowCx::button` and
/// friends, and the walk's own row buttons), so a button cannot be
/// built text-only; only menu choice rows are plain text, because the
/// text is the choice. The icon is decorative: the button's label
/// stays its accessible name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ActionIconSpec {
    Glyph(&'static str),
    ImageSearch,
    MouseDrag,
    Grid,
    Mouse(MouseButton),
    Key {
        label: String,
        pressed: bool,
    },
    /// An emoji, in its own colours.
    Emoji(String),
    /// A filled circle: every record button.
    Record,
    /// A window outline with its right strip filled: the right
    /// panel, while it has nothing to edit.
    PanelRight,
}

impl ActionIconSpec {
    /// The first emoji of `name`, if it has one.
    pub fn emoji_of(name: &str) -> Option<Self> {
        crate::emoji::first_in(name).map(|emoji| Self::Emoji(emoji.to_owned()))
    }

    /// The icon for an action type with no per-action payload.
    pub fn for_type(action_type: ActionType) -> Self {
        match action_type {
            ActionType::Move => Self::MouseDrag,
            ActionType::FollowPath => Self::Glyph(glyph::PATH),
            ActionType::ImageSearch => Self::ImageSearch,
            ActionType::ForEachCell => Self::Grid,
            other => Self::Glyph(other.icon()),
        }
    }
}

/// The glyphs buttons lead with (Phosphor regular), aliased so app
/// views name a meaning without naming the font crate.
pub mod glyph {
    use egui_phosphor::regular;

    pub const ARCHIVE: &str = regular::ARCHIVE;
    pub const DOTS_SIX_VERTICAL: &str = regular::DOTS_SIX_VERTICAL;
    pub const DOWNLOAD_SIMPLE: &str = regular::DOWNLOAD_SIMPLE;
    pub const TRAY_ARROW_DOWN: &str = regular::TRAY_ARROW_DOWN;
    pub const UPLOAD_SIMPLE: &str = regular::UPLOAD_SIMPLE;
    pub const ARROW_CLOCKWISE: &str = regular::ARROW_CLOCKWISE;
    pub const ARROW_COUNTER_CLOCKWISE: &str = regular::ARROW_COUNTER_CLOCKWISE;
    pub const BOOK_OPEN: &str = regular::BOOK_OPEN;
    pub const BRACKETS_CURLY: &str = regular::BRACKETS_CURLY;
    pub const BRACKETS_SQUARE: &str = regular::BRACKETS_SQUARE;
    pub const CARET_DOWN: &str = regular::CARET_DOWN;
    pub const CARET_RIGHT: &str = regular::CARET_RIGHT;
    pub const CHECK: &str = regular::CHECK;
    pub const COMMAND: &str = regular::COMMAND;
    pub const COPY: &str = regular::COPY;
    pub const SCISSORS: &str = regular::SCISSORS;
    pub const CLIPBOARD: &str = regular::CLIPBOARD;
    pub const SHIELD_CHECK: &str = regular::SHIELD_CHECK;
    pub const SLIDERS_HORIZONTAL: &str = regular::SLIDERS_HORIZONTAL;
    pub const SPEAKER_HIGH: &str = regular::SPEAKER_HIGH;
    pub const ERASER: &str = regular::ERASER;
    pub const FLOPPY_DISK: &str = regular::FLOPPY_DISK;
    pub const FOLDER: &str = regular::FOLDER;
    pub const FOLDER_OPEN: &str = regular::FOLDER_OPEN;
    pub const GEAR: &str = regular::GEAR;
    pub const HASH: &str = regular::HASH;
    pub const HOUSE: &str = regular::HOUSE;
    pub const IMAGE: &str = regular::IMAGE;
    pub const MAGNIFYING_GLASS: &str = regular::MAGNIFYING_GLASS;
    pub const ARROWS_IN_SIMPLE: &str = regular::ARROWS_IN_SIMPLE;
    pub const ARROWS_OUT_SIMPLE: &str = regular::ARROWS_OUT_SIMPLE;
    pub const CAMERA: &str = regular::CAMERA;
    pub const CROSSHAIR: &str = regular::CROSSHAIR;
    pub const PALETTE: &str = regular::PALETTE;
    pub const EYEDROPPER: &str = regular::EYEDROPPER;
    pub const PAUSE: &str = regular::PAUSE;
    pub const MINUS: &str = regular::MINUS;
    pub const PENCIL: &str = regular::PENCIL;
    pub const PLAY: &str = regular::PLAY;
    pub const PLUS: &str = regular::PLUS;
    pub const SPARKLE: &str = regular::SPARKLE;
    pub const NEWSPAPER: &str = regular::NEWSPAPER;
    pub const FLOW_ARROW: &str = regular::FLOW_ARROW;
    pub const SMILEY: &str = regular::SMILEY;
    pub const STAR: &str = regular::STAR;
    pub const STOP: &str = regular::STOP;
    pub const TAG: &str = regular::TAG;
    pub const TIMER: &str = regular::TIMER;
    pub const TREE_STRUCTURE: &str = regular::TREE_STRUCTURE;
    pub const SQUARE: &str = regular::SQUARE;
    pub const SQUARE_SPLIT_VERTICAL: &str = regular::SQUARE_SPLIT_VERTICAL;
    pub const TRASH: &str = regular::TRASH;
    pub const WARNING: &str = regular::WARNING;
    pub const X: &str = regular::X;
    // The Data Editor's tabs: a database for the page,
    // then one glyph per entity kind.
    pub const DATABASE: &str = regular::DATABASE;
    pub const APP_WINDOW: &str = regular::APP_WINDOW;
    pub const STACK: &str = regular::STACK;
    pub const MAP_PIN: &str = regular::MAP_PIN;
    pub const SQUARES_FOUR: &str = regular::SQUARES_FOUR;
    pub const CIRCLE: &str = regular::CIRCLE;
    pub const MAP_TRIFOLD: &str = regular::MAP_TRIFOLD;
    pub const PATH: &str = regular::PATH;
    pub const PLAY_CIRCLE: &str = regular::PLAY_CIRCLE;
    // Shell chrome (page-shell): the palette and the logs window.
    pub const LIST_BULLETS: &str = regular::LIST_BULLETS;
}

/// Stroke width relative to the icon side: thin enough that hollow
/// features (the lens, the mouse body) stay open at fractional scales.
fn stroke_width(side: f32) -> f32 {
    let side = side.max(1.0);
    (side * 0.055).clamp(0.5, side * 0.08)
}

/// Paint `spec` centred in `rect` at `color`.
pub(crate) fn paint(
    painter: &egui::Painter,
    rect: egui::Rect,
    spec: &ActionIconSpec,
    color: egui::Color32,
) {
    let pen = Pen::new(painter);
    match spec {
        ActionIconSpec::Glyph(glyph) => {
            let side = rect.width().min(rect.height());
            paint_letters(&pen, rect, color, glyph, side * 0.85, f32::INFINITY);
        }
        ActionIconSpec::ImageSearch => paint_image_search(&pen, rect, color),
        ActionIconSpec::MouseDrag => paint_mouse_drag(&pen, rect, color),
        ActionIconSpec::Grid => paint_grid(&pen, rect, color),
        ActionIconSpec::Mouse(button) => paint_mouse_button(&pen, rect, color, *button),
        ActionIconSpec::Key { label, pressed } => paint_keycap(&pen, rect, color, label, *pressed),
        ActionIconSpec::Emoji(emoji) => {
            let side = rect.width().min(rect.height());
            paint_letters(&pen, rect, color, emoji, side, side);
        }
        ActionIconSpec::Record => {
            let radius = Points::measured(rect.width().min(rect.height()) * 0.35);
            pen.circle_filled(rect.center(), radius, color);
        }
        ActionIconSpec::PanelRight => paint_panel(&pen, rect, color),
    }
}

/// `tex`'s size fitted into a square `side` wide, at its own
/// proportions.
pub(crate) fn fitted_size(ctx: &egui::Context, tex: egui::TextureId, side: f32) -> egui::Vec2 {
    let size = ctx
        .tex_manager()
        .read()
        .meta(tex)
        .map(|meta| meta.resolution);
    size.map_or(egui::Vec2::splat(side), |[w, h]| {
        let (w, h) = (w as f32, h as f32);
        egui::vec2(w, h) * super::image_view::fit_scale(w, h, side, side)
    })
}

/// Paint `tex` fitted into `rect`, at its own proportions.
pub(crate) fn paint_texture_icon(ui: &egui::Ui, tex: egui::TextureId, rect: egui::Rect) {
    let uv = super::image_view::full_uv();
    let side = rect.width().min(rect.height());
    let image = egui::Rect::from_center_size(rect.center(), fitted_size(ui.ctx(), tex, side));
    Pen::new(ui.painter()).image(tex, image, uv, egui::Color32::WHITE);
}

/// Allocate the one icon square and paint a texture in it (a
/// program's or an item's saved icon beside its name).
pub(crate) fn texture_icon(ui: &mut egui::Ui, tex: egui::TextureId) -> egui::Response {
    let side = sqyre_theme::Size::Icon.points();
    let (rect, response) = ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
    paint_texture_icon(ui, tex, rect);
    response
}

/// Paint a form field's icon. The field's name is the accessible
/// name; the caller puts the name, help and problems on the tooltip.
pub(crate) fn field_icon(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let response = action_icon(
        ui,
        &ActionIconSpec::Glyph(super::field_glyph::field_glyph(label)),
        Points::from(sqyre_theme::Size::Icon),
        ui.visuals().text_color(),
    );
    super::labeled(&response, egui::Role::Label, true, label);
    response
}

/// Allocate a square and paint an action icon in it.
pub(crate) fn action_icon(
    ui: &mut egui::Ui,
    spec: &ActionIconSpec,
    side: Points,
    color: egui::Color32,
) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(side.get(), side.get()), egui::Sense::hover());
    paint(ui.painter(), rect, spec, color);
    response
}

fn paint_image_search(pen: &Pen<'_>, rect: egui::Rect, color: egui::Color32) {
    let s = rect.width().min(rect.height());
    let c = rect.center();
    let p = |x: f32, y: f32| egui::pos2(c.x + s * x, c.y + s * y);
    let stroke = pen.stroke(Points::measured(stroke_width(s)), color);
    // Lens radius in icon units; well above stroke/2 so the circle
    // stays hollow after antialiasing at fractional pixels-per-point.
    let lens_r = 0.20f32;
    let (left, top, right, bottom) = (-0.42, -0.38, 0.22, 0.18);
    pen.line(
        vec![
            p(right, bottom - lens_r),
            p(right, top),
            p(left, top),
            p(left, bottom),
            p(right - lens_r, bottom),
        ],
        stroke,
    );
    pen.line(vec![p(-0.36, 0.12), p(-0.2, -0.1), p(-0.06, 0.06)], stroke);
    pen.circle_filled(p(0.06, -0.22), Points::measured(s * 0.05), color);
    let lens = p(right, bottom);
    pen.circle_stroke(lens, Points::measured(s * lens_r), stroke);
    let d = std::f32::consts::FRAC_1_SQRT_2;
    pen.segment(
        [
            lens + egui::vec2(d, d) * s * lens_r,
            lens + egui::vec2(d, d) * s * (lens_r + 0.15),
        ],
        stroke,
    );
}

fn paint_mouse_drag(pen: &Pen<'_>, rect: egui::Rect, color: egui::Color32) {
    let s = rect.width().min(rect.height());
    let c = rect.center();
    let stroke = pen.stroke(Points::measured(stroke_width(s)), color);
    let body = egui::Rect::from_center_size(
        egui::pos2(c.x + s * 0.18, c.y),
        egui::vec2(s * 0.42, s * 0.64),
    );
    pen.rect_stroke(
        body,
        Points::measured(body.width() * 0.5),
        stroke,
        egui::StrokeKind::Middle,
    );
    pen.segment(
        [
            egui::pos2(body.center().x, body.top()),
            egui::pos2(body.center().x, body.top() + body.height() * 0.32),
        ],
        stroke,
    );
    let tail_end = body.left() - s * 0.08;
    for (dy, len) in [(-0.16, 0.2), (0.0, 0.32), (0.16, 0.2)] {
        let y = c.y + s * dy;
        pen.segment(
            [egui::pos2(tail_end - s * len, y), egui::pos2(tail_end, y)],
            stroke,
        );
    }
}

fn paint_panel(pen: &Pen<'_>, rect: egui::Rect, color: egui::Color32) {
    let s = rect.width().min(rect.height());
    let stroke = pen.stroke(Points::measured(stroke_width(s)), color);
    let frame = egui::Rect::from_center_size(rect.center(), egui::vec2(s * 0.85, s * 0.7));
    pen.rect_stroke(
        frame,
        Points::measured(s * 0.08),
        stroke,
        egui::StrokeKind::Middle,
    );
    let strip_w = frame.width() * 0.3;
    let strip = frame.with_min_x(frame.right() - strip_w);
    pen.rect_filled(strip, Points::measured(s * 0.08), color);
}

fn paint_grid(pen: &Pen<'_>, rect: egui::Rect, color: egui::Color32) {
    let s = rect.width().min(rect.height());
    let stroke = pen.stroke(Points::measured(stroke_width(s)), color);
    let grid = egui::Rect::from_center_size(rect.center(), egui::vec2(s * 0.8, s * 0.8));
    pen.rect_stroke(
        grid,
        Points::measured(s * 0.08),
        stroke,
        egui::StrokeKind::Middle,
    );
    for t in [1.0 / 3.0, 2.0 / 3.0] {
        let x = grid.left() + grid.width() * t;
        let y = grid.top() + grid.height() * t;
        pen.segment(
            [egui::pos2(x, grid.top()), egui::pos2(x, grid.bottom())],
            stroke,
        );
        pen.segment(
            [egui::pos2(grid.left(), y), egui::pos2(grid.right(), y)],
            stroke,
        );
    }
}

fn arc(center: egui::Pos2, radius: f32, from: f32, to: f32) -> impl Iterator<Item = egui::Pos2> {
    const STEPS: usize = 6;
    (0..=STEPS).map(move |i| {
        let a = from + (to - from) * i as f32 / STEPS as f32;
        center + egui::vec2(a.cos(), a.sin()) * radius
    })
}

fn paint_mouse_button(pen: &Pen<'_>, rect: egui::Rect, color: egui::Color32, button: MouseButton) {
    use std::f32::consts::{FRAC_PI_2, PI, TAU};

    let s = rect.width().min(rect.height());
    let c = rect.center();
    let stroke = pen.stroke(Points::measured(stroke_width(s)), color);
    let body = egui::Rect::from_center_size(c, egui::vec2(s * 0.6, s * 0.92));
    let r = body.width() * 0.5;
    let top_c = egui::pos2(c.x, body.top() + r);
    let bottom_c = egui::pos2(c.x, body.bottom() - r);
    let split = body.top() + body.height() * 0.42;

    let fill: Option<Vec<egui::Pos2>> = match button {
        MouseButton::Left => Some(
            arc(top_c, r, PI, PI + FRAC_PI_2)
                .chain([egui::pos2(c.x, split), egui::pos2(body.left(), split)])
                .collect(),
        ),
        MouseButton::Right => Some(
            arc(top_c, r, PI + FRAC_PI_2, TAU)
                .chain([egui::pos2(body.right(), split), egui::pos2(c.x, split)])
                .collect(),
        ),
        MouseButton::Middle | MouseButton::Mouse4 | MouseButton::Mouse5 => None,
    };
    if let Some(points) = fill {
        pen.polygon_filled(points, color);
    }

    let outline: Vec<egui::Pos2> = arc(top_c, r, PI, TAU)
        .chain(arc(bottom_c, r, 0.0, PI))
        .collect();
    pen.closed_line(outline, stroke);
    pen.segment(
        [
            egui::pos2(body.left(), split),
            egui::pos2(body.right(), split),
        ],
        stroke,
    );
    pen.segment(
        [egui::pos2(c.x, body.top()), egui::pos2(c.x, split)],
        stroke,
    );
    if button == MouseButton::Middle {
        let wheel = egui::Rect::from_center_size(
            egui::pos2(c.x, (body.top() + split) * 0.5 + s * 0.02),
            egui::vec2(s * 0.18, s * 0.24),
        );
        pen.rect_filled(wheel, Points::measured(wheel.width() * 0.5), color);
    }
    if matches!(button, MouseButton::Mouse4 | MouseButton::Mouse5) {
        let side = egui::vec2(s * 0.10, s * 0.16);
        let y = if button == MouseButton::Mouse5 {
            split + s * 0.04
        } else {
            split + s * 0.24
        };
        let nub = egui::Rect::from_center_size(egui::pos2(body.left() - side.x * 0.15, y), side);
        pen.rect_filled(nub, Points::ZERO, color);
    }
}

fn paint_keycap(pen: &Pen<'_>, rect: egui::Rect, color: egui::Color32, label: &str, pressed: bool) {
    let s = rect.width().min(rect.height());
    let cap = egui::Rect::from_center_size(rect.center(), egui::vec2(s * 0.96, s * 0.84));
    let rounding = s * 0.18;
    let text_color = if pressed {
        pen.rect_filled(cap, Points::measured(rounding), color);
        crate::shell::readable_on(color)
    } else {
        pen.rect_stroke(
            cap,
            Points::measured(rounding),
            pen.stroke(Points::measured(stroke_width(s)), color),
            egui::StrokeKind::Inside,
        );
        color
    };

    let max_w = cap.width() - s * 0.2;
    paint_letters(pen, cap, text_color, label, s * 0.6, max_w);
}

/// Paint `letters` centred in `rect`, `size` high, or smaller where they
/// would be wider than `max_w`.
fn paint_letters(
    pen: &Pen<'_>,
    rect: egui::Rect,
    color: egui::Color32,
    letters: &str,
    size: f32,
    max_w: f32,
) {
    let layout =
        |size: f32| pen.layout_no_wrap(letters.to_owned(), egui::FontId::proportional(size), color);
    let mut galley = layout(size);
    if galley.size().x > max_w {
        galley = layout(size * max_w / galley.size().x);
    }
    let pos = if galley.mesh_bounds.is_positive() {
        rect.center() - galley.mesh_bounds.center().to_vec2()
    } else {
        rect.center() - galley.size() * 0.5
    };
    pen.galley(pos, galley, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn type_icons_cover_move_image_search_and_grid() {
        assert_eq!(
            ActionIconSpec::for_type(ActionType::Move),
            ActionIconSpec::MouseDrag
        );
        assert_eq!(
            ActionIconSpec::for_type(ActionType::ImageSearch),
            ActionIconSpec::ImageSearch
        );
        assert_eq!(
            ActionIconSpec::for_type(ActionType::ForEachCell),
            ActionIconSpec::Grid
        );
        assert!(matches!(
            ActionIconSpec::for_type(ActionType::Wait),
            ActionIconSpec::Glyph(_)
        ));
    }

    #[test]
    fn lens_stays_hollow_at_every_size() {
        for side in [8.0_f32, 10.0, 12.0, 16.0, 20.0, 32.0] {
            let stroke = stroke_width(side);
            let lens_r = side * 0.20;
            assert!(
                stroke * 0.5 + lens_r * 0.35 < lens_r,
                "side={side}: stroke {stroke} fills lens radius {lens_r}"
            );
        }
    }

    /// Fill polygons of a mouse-button icon, as painted.
    fn mouse_button_fills(button: MouseButton) -> Vec<Vec<egui::Pos2>> {
        let ctx = egui::Context::default();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(32.0, 32.0));
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            paint(
                ui.painter(),
                rect,
                &ActionIconSpec::Mouse(button),
                egui::Color32::WHITE,
            );
        });
        output.textures_delta.clear();
        let mut fills = Vec::new();
        fn collect(shape: &egui::Shape, fills: &mut Vec<Vec<egui::Pos2>>) {
            match shape {
                egui::Shape::Path(path) if path.fill != egui::Color32::TRANSPARENT => {
                    fills.push(path.points.clone());
                }
                egui::Shape::Rect(rect) if rect.fill != egui::Color32::TRANSPARENT => {
                    fills.push(vec![
                        rect.rect.left_top(),
                        rect.rect.right_top(),
                        rect.rect.right_bottom(),
                        rect.rect.left_bottom(),
                    ]);
                }
                egui::Shape::Vec(shapes) => {
                    shapes.iter().for_each(|shape| collect(shape, fills));
                }
                _ => {}
            }
        }
        for clipped in &output.shapes {
            collect(&clipped.shape, &mut fills);
        }
        fills
    }

    #[test]
    fn a_mouse_press_fills_only_that_button() {
        let mid = 16.0;
        let left = mouse_button_fills(MouseButton::Left);
        assert_eq!(left.len(), 1, "left fills one button");
        assert!(
            left[0].iter().all(|p| p.x <= mid + 0.01),
            "left fill stays on the left: {:?}",
            left[0]
        );
        assert!(
            left[0].iter().any(|p| p.x < mid - 1.0),
            "left fill reaches the left button"
        );

        let right = mouse_button_fills(MouseButton::Right);
        assert_eq!(right.len(), 1, "right fills one button");
        assert!(
            right[0].iter().all(|p| p.x >= mid - 0.01),
            "right fill stays on the right: {:?}",
            right[0]
        );
        assert!(
            right[0].iter().any(|p| p.x > mid + 1.0),
            "right fill reaches the right button"
        );

        let middle = mouse_button_fills(MouseButton::Middle);
        assert_eq!(middle.len(), 1, "middle fills the wheel, not a button");
        assert!(
            middle[0].iter().all(|p| (p.x - mid).abs() < 8.0),
            "middle fill stays on the wheel: {:?}",
            middle[0]
        );

        let mouse4 = mouse_button_fills(MouseButton::Mouse4);
        let mouse5 = mouse_button_fills(MouseButton::Mouse5);
        assert_eq!(mouse4.len(), 1, "mouse4 fills one side button");
        assert_eq!(mouse5.len(), 1, "mouse5 fills one side button");
        let mouse4_y = mouse4[0].iter().map(|p| p.y).sum::<f32>() / mouse4[0].len() as f32;
        let mouse5_y = mouse5[0].iter().map(|p| p.y).sum::<f32>() / mouse5[0].len() as f32;
        assert!(
            mouse4_y > mouse5_y,
            "mouse4 sits below mouse5: {mouse4_y} vs {mouse5_y}"
        );
        assert!(
            mouse4[0].iter().all(|p| p.x < mid),
            "mouse4 fill stays on the side: {:?}",
            mouse4[0]
        );
    }
}
