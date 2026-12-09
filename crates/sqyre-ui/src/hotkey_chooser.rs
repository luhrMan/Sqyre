//! Near-cursor menu when several macros share a hotkey chord: an always-on-top
//! viewport listing them. The host keeps a [`ChooserMenu`] while it is open and
//! starts the pick it reports.

use egui::{Pos2, Vec2, ViewportBuilder, ViewportId};

/// Gap between the desktop cursor and the menu's top-left (points).
pub const MENU_OFFSET: Vec2 = Vec2::new(12.0, 12.0);

const CHOOSER_ID: &str = "sqyre_hotkey_chooser";
const MIN_W: f32 = 180.0;
const MAX_W: f32 = 360.0;
/// Title band above chooser rows (Small label); not a list-row metric.
const TITLE_H: f32 = 12.0 + 8.0 + 2.0;

/// Match [`crate::theme::popup_frame`] padding when sizing the chooser viewport.
fn chooser_pad(ctx: &egui::Context) -> egui::Vec2 {
    let m = crate::theme::popup_frame_ctx(ctx).inner_margin;
    egui::vec2(f32::from(m.left), f32::from(m.top))
}

/// Menu title for a chord label (`"ctrl + f1"`); generic when there is none.
pub fn chooser_title(chord_label: &str) -> String {
    if chord_label.is_empty() {
        "Choose macro".to_string()
    } else {
        format!("Hotkey: {chord_label}")
    }
}

/// An open egui chooser: its rows, title, screen position and keyboard
/// highlight. Hosts drop it once [`ChooserMenu::show`] reports a pick or dismiss.
#[derive(Debug, Clone)]
pub struct ChooserMenu {
    /// Macro names offered, in the order shown.
    pub names: Vec<String>,
    /// Chord being chosen, spaced for display (`"ctrl + f1"`).
    pub chord_label: String,
    /// Screen position in points, fixed when the menu opens.
    anchor: Pos2,
    /// Keyboard highlight index.
    selected: usize,
}

impl ChooserMenu {
    /// Place a menu just below-right of the desktop cursor, kept on the monitor.
    pub fn near_cursor(ctx: &egui::Context, names: Vec<String>, chord_label: String) -> Self {
        let size = chooser_size(ctx, &names, &chord_label);
        let monitor = ctx.input(|i| i.viewport().monitor_size);
        let anchor = clamp_to_monitor(cursor_screen_points(ctx), size, monitor);
        Self {
            names,
            chord_label,
            anchor,
            selected: 0,
        }
    }

    /// Screen position in points.
    pub fn anchor(&self) -> Pos2 {
        self.anchor
    }

    /// Paint the menu viewport for this frame.
    pub fn show(&mut self, ctx: &egui::Context) -> ChooserOut {
        show_chooser(
            ctx,
            &self.names,
            &self.chord_label,
            self.anchor,
            &mut self.selected,
        )
    }
}

/// Desktop cursor in screen points plus [`MENU_OFFSET`]. egui viewport
/// `with_position` takes logical points (`physical / pixels_per_point`).
fn cursor_screen_points(ctx: &egui::Context) -> Pos2 {
    let ppp = ctx.pixels_per_point().max(0.01);
    if let Some((x, y)) = sqyre_ports::desktop_cursor_position() {
        return Pos2::new(x as f32 / ppp, y as f32 / ppp) + MENU_OFFSET;
    }
    // Last resort: egui pointer is already in points, but window-local — map to
    // screen via the root viewport outer rect when known.
    let local = ctx
        .pointer_latest_pos()
        .or_else(|| ctx.input(|i| i.pointer.hover_pos()))
        .unwrap_or(Pos2::new(80.0, 80.0));
    if let Some(outer) = ctx.input(|i| i.viewport().outer_rect) {
        return Pos2::new(outer.min.x + local.x, outer.min.y + local.y) + MENU_OFFSET;
    }
    local + MENU_OFFSET
}

/// Keep a `size` menu at `pos` inside a monitor of `monitor` points.
fn clamp_to_monitor(pos: Pos2, size: Vec2, monitor: Option<Vec2>) -> Pos2 {
    let Some(monitor) = monitor else {
        return pos;
    };
    Pos2::new(
        pos.x.clamp(0.0, (monitor.x - size.x).max(0.0)),
        pos.y.clamp(0.0, (monitor.y - size.y).max(0.0)),
    )
}

/// Viewport size for these rows and title.
fn chooser_size(ctx: &egui::Context, names: &[String], chord_label: &str) -> Vec2 {
    let row_count = names.len().max(1) as f32;
    let pad = chooser_pad(ctx);
    let height = pad.y * 2.0 + TITLE_H + row_count * 18.0 + 4.0;
    let width = names
        .iter()
        .map(String::len)
        .chain(std::iter::once(chord_label.len()))
        .max()
        .unwrap_or(12) as f32
        * 8.0
        + pad.x * 2.0;
    egui::vec2(width.clamp(MIN_W, MAX_W), height)
}

/// What the chooser reported this frame.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ChooserOut {
    pub picked: Option<String>,
    pub dismissed: bool,
}

/// Paint the chooser viewport at `anchor` (screen points). `selected` is the
/// keyboard highlight, kept across frames.
fn show_chooser(
    ctx: &egui::Context,
    names: &[String],
    chord_label: &str,
    anchor: Pos2,
    selected: &mut usize,
) -> ChooserOut {
    let size = chooser_size(ctx, names, chord_label);
    let builder = ViewportBuilder::default()
        .with_title("Choose macro")
        .with_decorations(false)
        .with_resizable(false)
        .with_always_on_top()
        .with_taskbar(false)
        .with_active(true)
        .with_inner_size(size)
        .with_position(anchor);
    let mut picked = None;
    let mut dismiss = false;
    ctx.show_viewport_immediate(
        ViewportId::from_hash_of(CHOOSER_ID),
        builder,
        |ctx, _class| {
            egui::CentralPanel::default()
                .frame(crate::theme::popup_frame_ctx(ctx))
                .show(ctx, |ui| {
                    paint_chooser_body(ui, chord_label, names, selected, &mut picked, &mut dismiss);
                });
        },
    );
    if picked.is_none() && !dismiss {
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }
    ChooserOut {
        picked,
        dismissed: dismiss,
    }
}

fn paint_chooser_body(
    ui: &mut egui::Ui,
    chord_label: &str,
    names: &[String],
    selected: &mut usize,
    picked: &mut Option<String>,
    dismiss: &mut bool,
) {
    if crate::widgets::consume_escape(ui) {
        *dismiss = true;
        return;
    }
    ui.label(crate::text::caption(chooser_title(chord_label)));
    let rows: Vec<crate::layout::ListRow<usize>> = names
        .iter()
        .enumerate()
        .map(|(i, name)| crate::layout::ListRow::new(i, name.clone()))
        .collect();
    // Few rows at the cursor: the box hugs them all (no scrolling).
    let list_h = names.len().max(1) as f32 * crate::layout::RowSize::Compact.height(ui);
    let out = ui
        .allocate_ui(egui::vec2(ui.available_width(), list_h), |ui| {
            crate::layout::ListView::<usize>::new(egui::Id::new("hotkey_chooser_list"), "macros")
                .order(crate::layout::ListOrder::Given)
                .selected(Some((*selected).min(names.len().saturating_sub(1))))
                .keys(true)
                .show(ui, &rows)
        })
        .inner;
    if let Some(i) = out.clicked.or(out.activated) {
        *picked = names.get(i).cloned();
        return;
    }
    if let Some(i) = out.selected {
        *selected = i;
    }
    if crate::widgets::dismiss_row(ui, false) {
        *dismiss = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_near_the_monitor_edge_stays_on_screen() {
        let size = egui::vec2(200.0, 100.0);
        let monitor = Some(egui::vec2(1920.0, 1080.0));
        let pos = clamp_to_monitor(Pos2::new(1900.0, 1070.0), size, monitor);
        assert_eq!(pos, Pos2::new(1720.0, 980.0));
        let inside = Pos2::new(300.0, 200.0);
        assert_eq!(clamp_to_monitor(inside, size, monitor), inside);
        assert_eq!(
            clamp_to_monitor(Pos2::new(5000.0, 5000.0), size, None),
            Pos2::new(5000.0, 5000.0)
        );
    }

    #[test]
    fn clicking_a_chooser_row_picks_that_macro() {
        use egui_kittest::kittest::Queryable;
        let names = vec!["Alpha".to_owned(), "Beta".to_owned()];
        let mut harness = egui_kittest::Harness::new_ui_state(
            |ui, picked: &mut Option<String>| {
                let mut selected = 0;
                let mut dismiss = false;
                paint_chooser_body(ui, "Ctrl+A", &names, &mut selected, picked, &mut dismiss);
            },
            None,
        );
        harness.run();
        harness.get_by_label("Beta").click();
        harness.run();
        assert_eq!(harness.state().as_deref(), Some("Beta"));
    }
}
