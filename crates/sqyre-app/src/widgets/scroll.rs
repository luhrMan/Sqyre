//! Shared [`egui::ScrollArea`] builders for panels, floaters, and pickers.
//!
//! Prefer these over ad-hoc `ScrollArea::vertical()` / `::both()` so drag-scroll,
//! viewport caps, and horizontal overflow stay consistent.
//!
//! # When to use which
//!
//! | Helper | Use |
//! |--------|-----|
//! | [`dialog_scroll`] / [`scroll_both`] | Default for lists, forms, floater bodies — both axes; H-bar when content is wider |
//! | [`scroll_vertical`] | Intentional V-only: wrapping grids, tip bodies capped with wrap, surfaces that clip rows |
//! | [`show_overflow`] | Chrome painted directly when it fits; both-axis scroll only after a measured overflow |
//!
//! For dense single-line rows that must not wrap, call [`enable_dense_row_extend`]
//! inside a [`dialog_scroll`] body and **do not** `set_max_width(viewport)` (that
//! caps content and hides H-overflow). Grids that should reflow use
//! `horizontal_wrapped` instead. Macro tree stays V-only (egui_ltreeview width ratchet).

use egui::containers::scroll_area::{DragScroll, ScrollSource};

/// Wheel + scrollbar + click-drag. egui's default drag is touch-only (`OnTouch`).
pub const SCROLL_SOURCE: ScrollSource = ScrollSource::ALL;

/// Scroll source for areas that implement their own drag-scroll (e.g. macro tree).
pub const SCROLL_SOURCE_NO_DRAG: ScrollSource = ScrollSource {
    scroll_bar: true,
    drag: DragScroll::Never,
    mouse_wheel: true,
};

/// Vertical [`egui::ScrollArea`] with click-drag scrolling enabled.
pub fn scroll_vertical() -> egui::ScrollArea {
    egui::ScrollArea::vertical().scroll_source(SCROLL_SOURCE)
}

/// Bidirectional [`egui::ScrollArea`] with click-drag scrolling enabled.
pub fn scroll_both() -> egui::ScrollArea {
    egui::ScrollArea::both().scroll_source(SCROLL_SOURCE)
}

/// Bidirectional scroll that fills a capped viewport without expanding the parent.
///
/// Vertical-only `ScrollArea` + `auto_shrink([false, false])` expands to content
/// width and ratchets windows off-screen; enabling both axes keeps width at the
/// viewport (`(true, false) => inner_size` in egui).
pub fn dialog_scroll(max_w: f32, max_h: f32) -> egui::ScrollArea {
    scroll_both()
        .auto_shrink([false, false])
        .max_width(max_w.max(1.0))
        .max_height(max_h.max(1.0))
}

/// Show `scroll`. Scroll-host frames use [`crate::theme::SCROLL_HOST_TRAILING`]
/// so the bar sits near the fill edge (scroll-edge example map) — no reclaim.
pub fn show_scroll_edge<R>(
    ui: &mut egui::Ui,
    scroll: egui::ScrollArea,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::containers::scroll_area::ScrollAreaOutput<R> {
    scroll.show(ui, add_contents)
}

/// Same as [`show_scroll_edge`] (kept for call-site clarity on content-sized tips).
pub fn show_scroll_edge_fit<R>(
    ui: &mut egui::Ui,
    scroll: egui::ScrollArea,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::containers::scroll_area::ScrollAreaOutput<R> {
    scroll.show(ui, add_contents)
}

/// [`dialog_scroll`] shown in place.
pub fn show_dialog_scroll<R>(
    ui: &mut egui::Ui,
    max_w: f32,
    max_h: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::containers::scroll_area::ScrollAreaOutput<R> {
    show_dialog_scroll_mod(ui, max_w, max_h, |s| s, add_contents)
}

/// [`show_dialog_scroll`] plus a builder hook (`id_salt`, `stick_to_bottom`, …).
pub fn show_dialog_scroll_mod<R>(
    ui: &mut egui::Ui,
    max_w: f32,
    max_h: f32,
    modify: impl FnOnce(egui::ScrollArea) -> egui::ScrollArea,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::containers::scroll_area::ScrollAreaOutput<R> {
    modify(dialog_scroll(max_w, max_h)).show(ui, add_contents)
}

/// Prefer Extend so dense horizontal rows report their intrinsic width to a parent
/// [`dialog_scroll`] (H-bar when the pane is narrower).
pub fn enable_dense_row_extend(ui: &mut egui::Ui) {
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
}

/// Pixels past the viewport that still count as "fits", so a rounding error does
/// not flip a full-width row into a scrollbar.
const OVERFLOW_SLOP: f32 = 4.0;

/// Width the strip may occupy, from the current clip and max rect.
///
/// Not [`super::visible_width`]: that helper also caps to the dialog constrain
/// rect, which is inset from the root window, so a full-width toolbar would
/// always look wider than the budget.
fn overflow_width(ui: &egui::Ui) -> f32 {
    axis_limit(
        ui.available_width(),
        ui.clip_rect().width(),
        ui.max_rect().width(),
    )
}

/// Height the strip may occupy before it scrolls.
///
/// Top and bottom panels shrink-wrap, so their current height is the previous
/// frame's content, not the viewport. A row taller than that placeholder is not
/// off-screen; the panel grows. Those bars scroll vertically only past the
/// screen. Every other parent is a fixed pane, so the cap is that pane.
fn overflow_max_height(ui: &egui::Ui, frac: f32) -> f32 {
    let local = axis_limit(
        ui.available_height(),
        ui.clip_rect().height(),
        ui.max_rect().height(),
    );
    let shrink_wrap = !ui.stack().contained_in(egui::UiKind::ScrollArea)
        && (ui.stack().contained_in(egui::UiKind::TopPanel)
            || ui.stack().contained_in(egui::UiKind::BottomPanel));
    let room = if shrink_wrap {
        ui.ctx().content_rect().height().max(local)
    } else {
        local
    };
    let row = ui.spacing().interact_size.y.max(1.0);
    let floor = row.min(room).max(1.0);
    (room * frac).clamp(floor, room.max(floor))
}

fn axis_limit(avail: f32, clip: f32, max_rect: f32) -> f32 {
    let current = clip.min(max_rect);
    if current.is_finite() && current > 1.0 {
        // `avail` is infinite inside a parent scroll. A finite clip is the viewport.
        if avail.is_finite() {
            current.min(avail).max(1.0)
        } else {
            current
        }
    } else if avail.is_finite() && avail > 1.0 {
        avail
    } else {
        // No finite pane on this axis: the parent grows or already scrolls.
        // A 1px stand-in becomes a viewport that shows a sliver of the text.
        f32::INFINITY
    }
}

/// Paint `add_contents` in place when it fits. Scroll it when it does not.
///
/// When the strip scrolls, host frames already use [`crate::theme::SCROLL_HOST_TRAILING`] so the bar
/// sits on the fill edge (scroll-edge example map).
///
/// The first overflowing pass is discarded, so the clipped frame is not shown.
/// Later passes use a both-axis strip capped to the visible pane (`min_scrolled_*`
/// is 1 so egui's 64px floor cannot stretch a one-row bar). Drag-scroll is off
/// so buttons in the strip still receive clicks.
///
/// `max_height_frac` is the share of the visible height the strip may use before
/// it scrolls vertically (`1.0` for a single row: only overflow past the whole
/// pane). Width always scrolls past the visible width. `id` is scoped to the
/// parent `Ui`.
pub fn show_overflow<R>(
    ui: &mut egui::Ui,
    id: &str,
    max_height_frac: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let frac = max_height_frac.clamp(0.15, 1.0);
    let w = overflow_width(ui);
    let max_h = overflow_max_height(ui, frac);

    let size_id = ui.make_persistent_id(id).with("overflow_size");
    let flag_id = size_id.with("on");
    // `size_id` holds the last pass's measured size — the in-place measurement
    // while the strip paints unwrapped, and the scroll viewport's
    // `content_size` once scrolled. Both are a fresh "would it overflow" signal
    // every frame, so a measurement poisoned by a transient pane (egui's zoom
    // book-keeping can hand the strip a ~10_000pt pane for a single frame when
    // `set_zoom_factor` settles) or by content that shrank while scrolled heals
    // as soon as a scroll pass re-measures — but only if the stay check uses
    // the same slop as the entry check. A zero-slop stay check latches forever
    // on a `content_size` that lands a sub-pixel past the pane (`948.6 > 948`).
    let remembered = ui
        .ctx()
        .data(|d| d.get_temp::<egui::Vec2>(size_id))
        .unwrap_or(egui::Vec2::ZERO);
    // Pane width this strip was last laid out in. A central panel expands
    // `min_rect` to the whole pane before content, so an in-place width
    // measurement *is* that pane. When a neighbor slides open (macro list),
    // the pane narrows and the stale width looks like overflow. The strip
    // would then reserve `max_height_frac` of the pane and shove whatever
    // follows (the macro tree) toward the bottom until the width settles.
    let budget_id = size_id.with("budget");
    let prev_budget = ui.ctx().data(|d| d.get_temp::<f32>(budget_id));
    let width_over = |size: f32| w.is_finite() && size > w + OVERFLOW_SLOP;
    let height_over = |size: f32| max_h.is_finite() && size > max_h + OVERFLOW_SLOP;
    let mut overflow =
        remembered.x > 0.0 && (width_over(remembered.x) || height_over(remembered.y));
    if overflow
        && !height_over(remembered.y)
        && prev_budget.is_some_and(|prev| remembered.x <= prev + OVERFLOW_SLOP)
    {
        overflow = false;
    }
    if w.is_finite() {
        ui.ctx().data_mut(|d| d.insert_temp(budget_id, w));
    }

    if overflow {
        let row = ui.spacing().interact_size.y.max(1.0);
        // An unbounded axis must not be passed to `max_height` as infinity: the
        // viewport collapses to a sliver. Use the measured content size instead.
        let scroll_w = if w.is_finite() {
            w
        } else {
            remembered.x.max(1.0)
        };
        let scroll_h = if max_h.is_finite() {
            max_h
        } else {
            remembered.y.max(row)
        };
        let out = scroll_both()
            .id_salt(id)
            .scroll_source(SCROLL_SOURCE_NO_DRAG)
            .auto_shrink([false, true])
            .min_scrolled_width(1.0)
            .min_scrolled_height(1.0)
            .max_width(scroll_w)
            .max_height(scroll_h)
            .show(ui, |ui| {
                enable_dense_row_extend(ui);
                add_contents(ui)
            });
        ui.ctx()
            .data_mut(|d| d.insert_temp(size_id, out.content_size));
        out.inner
    } else {
        // Cursor advance, not `min_rect`: a central panel expands `min_rect` to
        // its max rect before content, so that rect is the whole pane.
        // `x0` is the entry cursor, not `max_rect().left()`: the strip can share
        // a `ui.horizontal` with leading siblings, and `min_rect` spans them all.
        let x0 = ui.cursor().min.x;
        let y0 = ui.cursor().min.y;
        let spacing_y = ui.spacing().item_spacing.y;
        let inner = add_contents(ui);
        let size = egui::vec2(
            (ui.min_rect().right() - x0).max(0.0),
            (ui.cursor().min.y - y0 - spacing_y).max(0.0),
        );
        let overflows_now = width_over(size.x) || height_over(size.y);
        ui.ctx().data_mut(|d| {
            d.insert_temp(size_id, size);
            d.insert_temp(flag_id, overflows_now);
        });
        if overflows_now {
            ui.ctx().request_discard("overflow strip");
        }
        inner
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A measurement taken under a transient oversized pane must not keep the
    /// strip scrolled once the pane shrinks back. egui's `set_zoom_factor`
    /// book-keeping can produce such a pane for a single frame (`screen_rect`
    /// scaled from the 10_000pt `InputState` default); the scroll pass's
    /// `content_size` re-measures under the real pane and must clear it.
    #[test]
    fn transient_oversize_pane_does_not_latch_scroll() {
        let ctx = egui::Context::default();
        let mut flag_id = None;
        let mut run = |pane: egui::Vec2| {
            ctx.run_ui(egui::RawInput::default(), |ui| {
                let pane = egui::Rect::from_min_size(ui.max_rect().min, pane);
                let mut pane_ui = ui.new_child(egui::UiBuilder::new().max_rect(pane));
                pane_ui.set_clip_rect(pane);
                // Panels expand `min_rect` to their rect before content runs.
                pane_ui.expand_to_include_rect(pane);
                show_overflow(&mut pane_ui, "row", 1.0, |ui| {
                    ui.horizontal(|ui| {
                        let _ = ui.button("Fits");
                    });
                });
                flag_id = Some(
                    pane_ui
                        .make_persistent_id("row")
                        .with("overflow_size")
                        .with("on"),
                );
            })
            .drop_without_applying_deltas();
        };
        // One giant transient pane (zoom book-keeping). Its tiny height
        // overflows the row vertically — the same poisoned measurement the
        // top bar records on a bogus frame — while the button fits fine at
        // the real pane below.
        run(egui::vec2(9_000.0, 10.0));
        for _ in 0..4 {
            run(egui::vec2(400.0, 100.0));
        }
        let flag = flag_id.and_then(|id| ctx.data(|d| d.get_temp::<bool>(id)));
        assert_eq!(flag, Some(false), "transient pane latched the strip");
    }

    /// The reverse: content that really does not fit must keep scrolling once
    /// the pane settles — the scroll pass keeps reporting an overflowing
    /// `content_size`.
    #[test]
    fn real_overflow_still_scrolls_when_pane_unchanged() {
        let ctx = egui::Context::default();
        let mut flag_id = None;
        for _ in 0..4 {
            ctx.run_ui(egui::RawInput::default(), |ui| {
                let pane = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(100.0, 400.0));
                let mut pane_ui = ui.new_child(egui::UiBuilder::new().max_rect(pane));
                pane_ui.set_clip_rect(pane);
                show_overflow(&mut pane_ui, "row", 1.0, |ui| {
                    ui.horizontal(|ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        for label in ["Programs", "Items", "Coordinates", "Tools"] {
                            let _ = ui.button(label);
                        }
                    });
                });
                flag_id = Some(
                    pane_ui
                        .make_persistent_id("row")
                        .with("overflow_size")
                        .with("on"),
                );
            })
            .drop_without_applying_deltas();
        }
        let flag = flag_id.and_then(|id| ctx.data(|d| d.get_temp::<bool>(id)));
        assert_eq!(flag, Some(true), "real overflow did not keep scrolling");
    }

    /// A strip inside a fixed-height row (ui.horizontal bounds children to the
    /// row) must keep the measured content height in scroll mode instead of
    /// letting the capped viewport clip the buttons.
    #[test]
    fn h_bar_does_not_clip_row_content() {
        let ctx = egui::Context::default();
        ctx.all_styles_mut(|style| style.spacing.scroll = crate::theme::scroll_style());
        let mut clipped = Vec::new();
        for _ in 0..4 {
            ctx.run_ui(egui::RawInput::default(), |ui| {
                let pane = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(240.0, 400.0));
                let mut pane_ui = ui.new_child(egui::UiBuilder::new().max_rect(pane));
                pane_ui.set_clip_rect(pane);
                pane_ui.horizontal(|ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let _ = ui.button("X");
                        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            show_overflow(ui, "row", 1.0, |ui| {
                                ui.horizontal(|ui| {
                                    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                                    for label in [
                                        "Programs",
                                        "Items",
                                        "Coordinates",
                                        "Tools",
                                        "Extra1",
                                        "Extra2",
                                    ] {
                                        let resp = ui.button(label);
                                        // Buttons scrolled past the viewport
                                        // clip horizontally — expected. Only
                                        // the vertical extent (the H-bar lane)
                                        // is checked.
                                        if resp.interact_rect.is_positive()
                                            && resp.interact_rect.max.y < resp.rect.max.y
                                        {
                                            clipped.push((label, resp.rect, resp.interact_rect));
                                        }
                                    }
                                });
                            });
                        });
                    });
                });
            })
            .drop_without_applying_deltas();
        }
        assert!(clipped.is_empty(), "H-bar clipped buttons: {clipped:?}");
    }

    #[test]
    fn overflow_strip_stays_inside_narrow_pane() {
        let ctx = egui::Context::default();
        let mut last_w = f32::MAX;
        for _ in 0..3 {
            ctx.run_ui(egui::RawInput::default(), |ui| {
                let pane = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(100.0, 400.0));
                let mut pane_ui = ui.new_child(egui::UiBuilder::new().max_rect(pane));
                pane_ui.set_clip_rect(pane);
                show_overflow(&mut pane_ui, "row", 0.5, |ui| {
                    ui.horizontal(|ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        for label in ["Programs", "Items", "Coordinates", "Tools"] {
                            let _ = ui.button(label);
                        }
                    });
                });
                last_w = pane_ui.min_rect().width();
            })
            .drop_without_applying_deltas();
        }
        assert!(
            last_w <= 100.5,
            "overflow strip widened the pane to {last_w}"
        );
    }

    /// A parent with no finite height (settings scroll content) must not collapse
    /// a one-line header into a 1px viewport.
    #[test]
    fn unbounded_height_does_not_collapse_the_row() {
        let ctx = egui::Context::default();
        let mut last_h = 0.0_f32;
        for _ in 0..3 {
            ctx.run_ui(egui::RawInput::default(), |ui| {
                let origin = ui.max_rect().min;
                let pane =
                    egui::Rect::from_min_max(origin, egui::pos2(origin.x + 240.0, f32::INFINITY));
                let mut pane_ui = ui.new_child(egui::UiBuilder::new().max_rect(pane));
                pane_ui.set_clip_rect(egui::Rect::from_min_max(
                    origin,
                    egui::pos2(f32::INFINITY, f32::INFINITY),
                ));
                show_overflow(&mut pane_ui, "Screen recording", 1.0, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Granted");
                        ui.label("Screen recording");
                    });
                });
                last_h = pane_ui.min_rect().height();
            })
            .drop_without_applying_deltas();
        }
        assert!(last_h > 12.0, "header collapsed to a sliver ({last_h}px)");
    }

    /// A scroll in a child rect narrower than the frame must not fling its bar
    /// across the gap into sibling space. Narrowing the frame body itself is
    /// different: that scroll *is* the frame, and its bar sits on the fill edge.
    #[test]
    fn column_bound_scroll_does_not_expand_past_a_gap() {
        let ctx = egui::Context::default();
        let mut viewport = egui::Rect::NOTHING;
        let mut frame_right = 0.0_f32;
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let pane = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(400.0, 300.0));
            let mut pane_ui = ui.new_child(egui::UiBuilder::new().max_rect(pane));
            pane_ui.set_clip_rect(pane);
            egui::Frame::new()
                .inner_margin(egui::Margin::same(crate::theme::SPACE_8 as i8))
                .show(&mut pane_ui, |ui| {
                    let content = ui.max_rect();
                    frame_right = content.max.x + 8.0;
                    // Column leaves a real gap to the frame edge.
                    let column =
                        egui::Rect::from_min_size(content.min, egui::vec2(200.0, content.height()));
                    let mut column_ui = ui.new_child(egui::UiBuilder::new().max_rect(column));
                    let avail_max = column_ui.available_rect_before_wrap().max;
                    let out = show_scroll_edge(
                        &mut column_ui,
                        egui::ScrollArea::vertical().auto_shrink([false, false]),
                        |ui| {
                            ui.allocate_space(egui::vec2(50.0, 500.0));
                        },
                    );
                    viewport = out.inner_rect;
                    assert!(
                        (viewport.max.x - avail_max.x).abs() < 1.0,
                        "column-bound scroll expanded {viewport:?} past {avail_max:?}",
                    );
                });
        })
        .drop_without_applying_deltas();
        assert!(
            frame_right - viewport.max.x > 40.0,
            "bar reached the frame edge {frame_right}, viewport {viewport:?}",
        );
    }

    /// A central panel pre-expands `min_rect` to the pane, so the in-place width
    /// measurement is the pane itself. Narrowing that pane (macro list sliding
    /// open) must not look like overflow and push the following widget down by
    /// `max_height_frac` of the pane.
    #[test]
    fn shrinking_pane_does_not_push_following_content_down() {
        let ctx = egui::Context::default();
        ctx.all_styles_mut(|style| style.spacing.scroll = crate::theme::scroll_style());
        let mut tree_y = Vec::new();
        for width in [800.0, 800.0, 640.0, 480.0, 360.0, 360.0] {
            ctx.run_ui(egui::RawInput::default(), |ui| {
                let pane = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(width, 600.0));
                let mut pane_ui = ui.new_child(egui::UiBuilder::new().max_rect(pane));
                pane_ui.set_clip_rect(pane);
                pane_ui.expand_to_include_rect(pane);
                show_overflow(&mut pane_ui, "editor_chrome", 0.7, |ui| {
                    ui.horizontal(|ui| {
                        let _ = ui.button("Run");
                        let _ = ui.button("Add");
                    });
                });
                tree_y.push(pane_ui.label("tree").rect.min.y);
            })
            .drop_without_applying_deltas();
        }
        let settled = tree_y[1];
        for (i, y) in tree_y.iter().enumerate() {
            assert!(
                (y - settled).abs() < 8.0,
                "tree jumped to {y} (settled {settled}) at step {i}: {tree_y:?}"
            );
        }
    }

    /// A row that really is wider than the pane scrolls sideways, but the strip
    /// stays as tall as the row. Claiming the pre-shrink viewport would reserve
    /// `max_height_frac` and park the next widget near the bottom of the pane.
    #[test]
    fn horizontal_overflow_does_not_claim_max_height() {
        let ctx = egui::Context::default();
        ctx.all_styles_mut(|style| style.spacing.scroll = crate::theme::scroll_style());
        let mut gap = 0.0_f32;
        for _ in 0..4 {
            ctx.run_ui(egui::RawInput::default(), |ui| {
                let pane = egui::Rect::from_min_size(ui.max_rect().min, egui::vec2(120.0, 600.0));
                let mut pane_ui = ui.new_child(egui::UiBuilder::new().max_rect(pane));
                pane_ui.set_clip_rect(pane);
                pane_ui.expand_to_include_rect(pane);
                let y0 = pane_ui.cursor().min.y;
                show_overflow(&mut pane_ui, "row", 0.7, |ui| {
                    ui.horizontal(|ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        for label in ["Programs", "Items", "Coordinates", "Tools"] {
                            let _ = ui.button(label);
                        }
                    });
                });
                gap = pane_ui.label("tree").rect.min.y - y0;
            })
            .drop_without_applying_deltas();
        }
        assert!(
            gap < 80.0,
            "horizontal overflow reserved the max-height viewport ({gap}px)"
        );
    }

    /// Pinned view tips cap width and height inside a popup frame, then ask the
    /// floating bar to sit on that frame. Fractional `pixels_per_point` used to
    /// leave the bar a margin inside the stroke or past it.
    #[test]
    fn framed_scrollbar_stays_on_the_stroke_across_ui_scales() {
        let scales = [1.0_f32, 1.1, 1.25, 1.33, 1.5, 1.75, 2.0, 2.5];
        let mut failures = Vec::new();
        for ppp in scales {
            let ctx = egui::Context::default();
            ctx.set_pixels_per_point(ppp);
            crate::theme::apply(&ctx);
            ctx.all_styles_mut(|style| style.spacing.scroll = crate::theme::scroll_style());
            let mut gap = f32::NAN;
            let mut bar_seen = false;
            let mut detail = String::new();
            for frame in 0..8 {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(900.0, 700.0),
                    )),
                    time: Some(frame as f64 * 0.1),
                    predicted_dt: 0.1,
                    ..Default::default()
                };
                let out = ctx.run_ui(input, |ui| {
                    egui::Area::new(egui::Id::new(("scale_tip", ppp.to_bits())))
                        .fixed_pos(egui::pos2(120.4, 80.2))
                        .constrain_to(ui.ctx().content_rect())
                        .show(ui.ctx(), |ui| {
                            crate::theme::popup_frame(ui).show(ui, |ui| {
                                ui.set_max_width(280.0);
                                ui.set_max_height(220.0);
                                show_scroll_edge_fit(ui, scroll_vertical().id_salt("body"), |ui| {
                                    ui.label("Searches a screen region for images.");
                                    ui.allocate_space(egui::vec2(240.0, 480.0));
                                });
                            });
                        });
                });
                let area = ctx.memory(|m| m.area_rect(egui::Id::new(("scale_tip", ppp.to_bits()))));
                if let Some(win) = area {
                    let bar_right = out
                        .shapes
                        .iter()
                        .filter_map(|c| match &c.shape {
                            egui::Shape::Rect(r)
                                if r.rect.width() <= 14.0
                                    && r.rect.height() > 40.0
                                    && r.rect.min.x >= win.left()
                                    && r.rect.min.x <= win.right() + 8.0 =>
                            {
                                Some(r.rect.max.x)
                            }
                            _ => None,
                        })
                        .fold(f32::NEG_INFINITY, f32::max);
                    if bar_right.is_finite() {
                        bar_seen = true;
                        gap = win.right() - bar_right;
                        detail = format!(
                            "ppp={ppp} frame={frame} gap={gap:.2} win={win:?} bar_right={bar_right:.2}"
                        );
                    }
                }
                out.drop_without_applying_deltas();
            }
            if !bar_seen {
                failures.push(format!("ppp={ppp}: no vertical bar"));
            } else if gap < 0.0 {
                failures.push(format!("{detail}: bar past fill edge"));
            } else {
                // Window edge includes the stroke; the bar sits on the fill
                // edge, one stroke inside. A pixel of snap is the whole budget.
                let px = 1.0 / ppp;
                let want = 1.0 + f32::from(crate::theme::SCROLL_HOST_TRAILING);
                let miss = (gap - want).abs();
                if miss > px + 0.05 {
                    failures.push(format!("{detail} miss={miss:.2} px={px:.2} want={want:.2}"));
                }
            }
        }
        assert!(
            failures.is_empty(),
            "scrollbar left the frame edge:\n{}",
            failures.join("\n")
        );
    }

    /// An overflow strip shares the frame with the rest of the body. Extending
    /// its clip to the stroke paints the strip's buttons outside the window.
    #[test]
    fn overflow_strip_stays_inside_the_frame_across_ui_scales() {
        let scales = [1.0_f32, 1.25, 1.5, 2.0];
        let mut failures = Vec::new();
        for ppp in scales {
            let ctx = egui::Context::default();
            ctx.set_pixels_per_point(ppp);
            crate::theme::apply(&ctx);
            for frame in 0..4 {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(480.0, 320.0),
                    )),
                    time: Some(frame as f64 * 0.1),
                    predicted_dt: 0.1,
                    ..Default::default()
                };
                let out = ctx.run_ui(input, |ui| {
                    egui::Area::new(egui::Id::new(("overflow_lane", ppp.to_bits())))
                        .fixed_pos(egui::pos2(12.0, 12.0))
                        .constrain_to(ui.ctx().content_rect())
                        .show(ui.ctx(), |ui| {
                            crate::theme::popup_frame(ui).show(ui, |ui| {
                                ui.set_max_width(440.0);
                                ui.label("Import AI response");
                                ui.allocate_space(egui::vec2(200.0, 400.0));
                                show_overflow(ui, "prompt_import", 1.0, |ui| {
                                    ui.horizontal(|ui| {
                                        let _ = ui.button("Validate");
                                        let _ = ui.button("Import");
                                    });
                                });
                            });
                        });
                });
                let win =
                    ctx.memory(|m| m.area_rect(egui::Id::new(("overflow_lane", ppp.to_bits()))));
                if let Some(win) = win {
                    for clipped in &out.shapes {
                        let egui::Shape::Text(text) = &clipped.shape else {
                            continue;
                        };
                        let label = text.galley.text();
                        if label != "Validate" && label != "Import" {
                            continue;
                        }
                        let visible = text.visual_bounding_rect().intersect(clipped.clip_rect);
                        if visible.is_positive() && !win.intersects(visible) {
                            failures.push(format!(
                                "ppp={ppp} frame={frame} {label:?} visible={visible:?} win={win:?}"
                            ));
                        }
                    }
                }
                out.drop_without_applying_deltas();
            }
        }
        assert!(
            failures.is_empty(),
            "overflow strip painted outside the frame:\n{}",
            failures.join("\n")
        );
    }

    /// A full-width overflow strip uses the same fill edge as a frame-body scroll.
    #[test]
    fn overflow_scrollbar_sits_on_the_frame_edge() {
        let scales = [1.0_f32, 1.25, 1.5, 2.0];
        let mut failures = Vec::new();
        for ppp in scales {
            let ctx = egui::Context::default();
            ctx.set_pixels_per_point(ppp);
            crate::theme::apply(&ctx);
            ctx.all_styles_mut(|style| style.spacing.scroll = crate::theme::scroll_style());
            let mut gap = f32::NAN;
            let mut bar_seen = false;
            let mut detail = String::new();
            for frame in 0..6 {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(900.0, 600.0),
                    )),
                    time: Some(frame as f64 * 0.1),
                    predicted_dt: 0.1,
                    ..Default::default()
                };
                let out = ctx.run_ui(input, |ui| {
                    egui::Area::new(egui::Id::new(("overflow_edge", ppp.to_bits())))
                        .fixed_pos(egui::pos2(40.0, 40.0))
                        .constrain_to(ui.ctx().content_rect())
                        .show(ui.ctx(), |ui| {
                            crate::theme::popup_frame(ui).show(ui, |ui| {
                                ui.set_max_width(220.0);
                                show_overflow(ui, "row", 1.0, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                                        for label in ["Programs", "Items", "Coordinates", "Tools"] {
                                            let _ = ui.button(label);
                                        }
                                    });
                                });
                            });
                        });
                });
                let area =
                    ctx.memory(|m| m.area_rect(egui::Id::new(("overflow_edge", ppp.to_bits()))));
                if let Some(win) = area {
                    let bar_right = out
                        .shapes
                        .iter()
                        .filter_map(|c| match &c.shape {
                            egui::Shape::Rect(r)
                                if r.rect.height() <= 14.0
                                    && r.rect.width() > 40.0
                                    && r.rect.min.y >= win.top()
                                    && r.rect.max.x <= win.right() + 8.0 =>
                            {
                                Some(r.rect.max.x)
                            }
                            _ => None,
                        })
                        .fold(f32::NEG_INFINITY, f32::max);
                    if bar_right.is_finite() {
                        bar_seen = true;
                        gap = win.right() - bar_right;
                        detail = format!(
                            "ppp={ppp} frame={frame} gap={gap:.2} win={win:?} bar_right={bar_right:.2}"
                        );
                    }
                }
                out.drop_without_applying_deltas();
            }
            if !bar_seen {
                failures.push(format!("ppp={ppp}: no horizontal bar"));
            } else if gap < 0.0 {
                failures.push(format!("{detail}: bar past fill edge"));
            } else {
                let px = 1.0 / ppp;
                let want = 1.0 + f32::from(crate::theme::SCROLL_HOST_TRAILING);
                let miss = (gap - want).abs();
                if miss > px + 0.05 {
                    failures.push(format!("{detail} miss={miss:.2} px={px:.2} want={want:.2}"));
                }
            }
        }
        assert!(
            failures.is_empty(),
            "overflow scrollbar left the frame edge:\n{}",
            failures.join("\n")
        );
    }
}
