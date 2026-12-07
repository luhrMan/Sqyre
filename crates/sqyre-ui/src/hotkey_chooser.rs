//! Near-cursor menu when several macros share a hotkey chord: an always-on-top
//! viewport listing them. The host owns the chooser state and starts the pick.

use egui::{Pos2, Vec2, ViewportBuilder, ViewportId};

const CHOOSER_ID: &str = "sqyre_hotkey_chooser";
const MIN_W: f32 = 180.0;
const MAX_W: f32 = 360.0;
/// Title band above chooser rows (Small label); not a list-row metric.
const TITLE_H: f32 = 12.0 + 8.0 + 2.0;

/// Match [`crate::theme::popup_frame`] padding when sizing the chooser viewport.
fn chooser_pad(ctx: &egui::Context) -> egui::Vec2 {
    let m = egui::Frame::popup(ctx.global_style().as_ref()).inner_margin;
    egui::vec2(f32::from(m.left), f32::from(m.top))
}

/// Viewport size for these rows and title.
pub fn chooser_size(ctx: &egui::Context, names: &[String], chord_label: &str) -> Vec2 {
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
/// keyboard highlight, kept by the host across frames.
pub fn show_chooser(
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
    ui.label(
        egui::RichText::new(if chord_label.is_empty() {
            "Choose macro".to_string()
        } else {
            format!("Hotkey: {chord_label}")
        })
        .small()
        .weak(),
    );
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
