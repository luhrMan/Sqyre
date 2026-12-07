//! Recording coords HUD: a small accent banner on the monitor edge opposite
//! the cursor, in its own always-on-top viewport (or in-window when the main
//! window stays visible on Wayland). The host picks the monitor and keeps the
//! frozen size and edge across frames.

use egui::{Pos2, TextStyle, Vec2, ViewportBuilder, ViewportClass, ViewportId};
use sqyre_ports::DesktopRect;

const HUD_ID: &str = "sqyre_recording_coords_hud";
const HUD_MARGIN: f32 = 12.0;
/// Horizontal label pad (`12.0` × 2).
const HUD_PAD_X: f32 = 12.0 * 2.0;
/// Vertical label pad (`8.0` × 2).
const HUD_PAD_Y: f32 = 8.0 * 2.0;
/// Width floor — same compact floater rung as tips / small dialogs.
const HUD_MIN_W: f32 = crate::layout::FLOATER_MIN_COMPACT[0];
/// Single-line banner height floor (`8.0` × 4 + `4.0`).
const HUD_MIN_H: f32 = 8.0 * 4.0 + 4.0;
/// Frame stroke is drawn outside the content; include it in the OS window size.
const HUD_STROKE: f32 = crate::theme::STROKE_HAIRLINE;
/// First-frame width slack so status text can grow without resizing (`8.0` × 10).
const HUD_WIDTH_SLACK: f32 = 8.0 * 10.0;
/// Fraction of monitor height used as dead-band so the HUD does not flip every
/// frame when the cursor skims the vertical midline.
const HUD_FLIP_HYSTERESIS: f32 = 0.18;

/// Widest HUD on a monitor `monitor_w` points wide.
pub fn max_width(monitor_w: f32) -> f32 {
    (monitor_w - HUD_MARGIN * 2.0).max(HUD_MIN_W)
}

/// OS window size for `text`, measured once on the first frame; the host keeps
/// it frozen afterwards (see [`freeze_hud_size`]).
pub fn first_size(ctx: &egui::Context, text: &str, max_w: f32) -> Vec2 {
    let style = ctx.global_style();
    let font = TextStyle::Body.resolve(&style);
    let color = crate::theme::tokens().accent;
    let text_max_w = (max_w - HUD_PAD_X - HUD_STROKE * 2.0).max(1.0);
    let galley = ctx.fonts_mut(|f| f.layout(text.to_string(), font, color, text_max_w));
    let panel_w = (galley.size().x + HUD_PAD_X)
        .ceil()
        .clamp(HUD_MIN_W, (max_w - HUD_STROKE * 2.0).max(HUD_MIN_W));
    let panel_h = (galley.size().y + HUD_PAD_Y).ceil().max(HUD_MIN_H);
    freeze_hud_size(
        None,
        Vec2::new(panel_w + HUD_STROKE * 2.0, panel_h + HUD_STROKE * 2.0),
        max_w,
    )
}

/// Paint the HUD in a deferred, click-through viewport at `pos` (points).
pub fn show_viewport(ctx: &egui::Context, text: String, at_top: bool, pos: Pos2, size: Vec2) {
    let panel = Vec2::new(
        (size.x - HUD_STROKE * 2.0).max(1.0),
        (size.y - HUD_STROKE * 2.0).max(1.0),
    );
    let builder = ViewportBuilder::default()
        .with_title("Sqyre recording")
        .with_decorations(false)
        .with_resizable(false)
        .with_always_on_top()
        .with_taskbar(false)
        // Must not steal keyboard focus — otherwise keys are not delivered to the
        // global hook / focused-key feed until the user clicks another window.
        .with_active(false)
        .with_mouse_passthrough(true)
        .with_inner_size([size.x, size.y])
        .with_position(pos);
    // Deferred: independent of the (possibly hidden) root viewport paint cycle,
    // as long as the parent keeps registering it each frame via request_repaint.
    ctx.show_viewport_deferred(
        ViewportId::from_hash_of(HUD_ID),
        builder,
        move |ui, class| {
            paint_hud_label(ui, class, &text, at_top, panel);
        },
    );
}

/// Prefer the edge opposite the cursor, with hysteresis so midline motion is stable.
pub fn pick_edge(current: Option<bool>, pointer_y: i32, monitor: DesktopRect) -> bool {
    let mid = monitor.y as f32 + monitor.h as f32 * 0.5;
    let band = (monitor.h as f32 * HUD_FLIP_HYSTERESIS).max(1.0);
    // `true` = banner on top (cursor is in the lower portion of the monitor).
    match current {
        Some(true) => (pointer_y as f32) >= mid - band,
        Some(false) => (pointer_y as f32) >= mid + band,
        None => (pointer_y as f32) >= mid,
    }
}

/// First-frame HUD size, then frozen. Growing `min_inner_size` each mouse-move
/// against `resizable(false)` max is a GNOME Mutter protocol error.
fn freeze_hud_size(existing: Option<Vec2>, needed: Vec2, max_w: f32) -> Vec2 {
    if let Some(s) = existing {
        return s;
    }
    Vec2::new(
        (needed.x + HUD_WIDTH_SLACK)
            .clamp(HUD_MIN_W, max_w)
            .round()
            .max(1.0),
        needed.y.round().max(HUD_MIN_H),
    )
}

/// Convert a physical-pixel monitor placement into egui points.
pub fn position(monitor: DesktopRect, at_top: bool, size: Vec2, ppp: f32) -> Pos2 {
    let (hud_w, hud_h) = (size.x, size.y);
    let mon_x = monitor.x as f32 / ppp;
    let mon_y = monitor.y as f32 / ppp;
    let mon_w = monitor.w as f32 / ppp;
    let mon_h = monitor.h as f32 / ppp;
    let x = mon_x + (mon_w - hud_w).max(0.0) * 0.5;
    let y = if at_top {
        mon_y + HUD_MARGIN
    } else {
        mon_y + (mon_h - hud_h - HUD_MARGIN).max(0.0)
    };
    Pos2::new(x, y)
}

fn hud_frame(_ctx: &egui::Context) -> egui::Frame {
    egui::Frame::NONE
        .fill(crate::theme::tokens().overlay_panel)
        .stroke(egui::Stroke::new(HUD_STROKE, crate::theme::tokens().accent))
        .corner_radius(egui::CornerRadius::same(crate::theme::RADIUS_MD))
}

#[expect(
    clippy::disallowed_methods,
    reason = "anchored recording HUD, not a dialog: no dialog bounds or viewport rescale"
)]
pub fn paint_in_window(ctx: &egui::Context, text: &str, at_top: bool) {
    let anchor = if at_top {
        egui::Align2::CENTER_TOP
    } else {
        egui::Align2::CENTER_BOTTOM
    };
    let offset = if at_top {
        [0.0, HUD_MARGIN]
    } else {
        [0.0, -HUD_MARGIN]
    };
    egui::Window::new("Recording")
        .collapsible(false)
        .resizable(false)
        .title_bar(false)
        .anchor(anchor, offset)
        .frame(hud_frame(ctx))
        .show(ctx, |ui| {
            ui.label(
                egui::RichText::new(text)
                    .color(crate::theme::tokens().accent)
                    .strong(),
            );
        });
}

fn paint_hud_label(ui: &mut egui::Ui, class: ViewportClass, text: &str, at_top: bool, panel: Vec2) {
    let frame = hud_frame(ui.ctx());

    if class == ViewportClass::EmbeddedWindow {
        paint_in_window(ui.ctx(), text, at_top);
        return;
    }

    frame.show(ui, |ui| {
        // Content area inside margins — not the full OS window (stroke lives outside).
        ui.set_min_size(Vec2::new(
            (panel.x - HUD_PAD_X).max(1.0),
            (panel.y - HUD_PAD_Y).max(1.0),
        ));
        ui.centered_and_justified(|ui| {
            ui.label(
                egui::RichText::new(text)
                    .color(crate::theme::tokens().accent)
                    .strong(),
            );
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hud_position_converts_physical_to_points() {
        let mon = DesktopRect {
            x: 100,
            y: 50,
            w: 1920,
            h: 1080,
        };
        let ppp = 1.7;
        let hud_w = 400.0;
        let hud_h = 40.0;
        let top = position(mon, true, egui::vec2(hud_w, hud_h), ppp);
        assert!((top.x - (100.0 / ppp + (1920.0 / ppp - hud_w) * 0.5)).abs() < 0.01);
        assert!((top.y - (50.0 / ppp + HUD_MARGIN)).abs() < 0.01);

        let bottom = position(mon, false, egui::vec2(hud_w, hud_h), ppp);
        assert!((bottom.x - top.x).abs() < 0.01);
        let expect_y = 50.0 / ppp + (1080.0 / ppp - hud_h - HUD_MARGIN);
        assert!((bottom.y - expect_y).abs() < 0.01);
    }

    #[test]
    fn freeze_hud_size_does_not_grow_after_first_frame() {
        let first = freeze_hud_size(None, Vec2::new(240.0, 40.0), 800.0);
        assert!((first.x - (240.0 + HUD_WIDTH_SLACK)).abs() < f32::EPSILON);
        let second = freeze_hud_size(Some(first), Vec2::new(500.0, 40.0), 800.0);
        assert_eq!(second, first);
    }

    #[test]
    fn hud_chrome_uses_shared_tokens() {
        assert_eq!(HUD_MARGIN, 12.0);
        assert_eq!(HUD_PAD_X, 12.0 * 2.0);
        assert_eq!(HUD_PAD_Y, 8.0 * 2.0);
        assert_eq!(HUD_MIN_W, crate::layout::FLOATER_MIN_COMPACT[0]);
        assert_eq!(HUD_MIN_H, 8.0 * 4.0 + 4.0);
        assert_eq!(HUD_STROKE, crate::theme::STROKE_HAIRLINE);
        assert_eq!(HUD_WIDTH_SLACK, 8.0 * 10.0);
        // Placement policy — not a spacing-scale step.
        assert_eq!(HUD_FLIP_HYSTERESIS, 0.18);
    }

    #[test]
    fn pick_hud_edge_uses_hysteresis() {
        let mon = DesktopRect {
            x: 0,
            y: 0,
            w: 1000,
            h: 1000,
        };
        // Mid = 500, band = 180.
        assert!(pick_edge(None, 600, mon)); // lower → top
        assert!(!pick_edge(None, 400, mon)); // upper → bottom

        // Sticky top until cursor moves well into the upper half.
        assert!(pick_edge(Some(true), 400, mon)); // still within band
        assert!(!pick_edge(Some(true), 300, mon)); // past band → flip

        // Sticky bottom until cursor moves well into the lower half.
        assert!(!pick_edge(Some(false), 600, mon));
        assert!(pick_edge(Some(false), 700, mon));
    }
}
