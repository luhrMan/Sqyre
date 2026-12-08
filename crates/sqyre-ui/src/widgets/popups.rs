//! Shared popup chrome: button-anchored popups, text-field suggestion
//! dropdowns, and the nested-popup bookkeeping that keeps a parent popup open
//! while the user clicks inside a popup it spawned.
//!
//! Right-click menus live in [`super::context_menu`].

use egui::{InnerResponse, PopupAnchor, PopupCloseBehavior, RectAlign};

/// Max height of every text-field suggestion dropdown.
pub(crate) const SUGGEST_POPUP_MAX_H: f32 = 180.0;

/// Rects of popups shown inside another popup this frame. See [`parent_popup`].
fn nested_rects_id() -> egui::Id {
    egui::Id::new("sqyre_nested_popup_rects")
}

/// Nested popup rects, stamped with the frame they were registered in so
/// stale rects (from frames with no [`parent_popup`]) never accumulate.
#[derive(Clone, Default)]
struct NestedRects {
    frame: u64,
    rects: Vec<egui::Rect>,
}

fn nested_rects(ctx: &egui::Context) -> Vec<egui::Rect> {
    let frame = ctx.cumulative_frame_nr();
    ctx.data(|d| d.get_temp::<NestedRects>(nested_rects_id()))
        .filter(|n| n.frame == frame)
        .map(|n| n.rects)
        .unwrap_or_default()
}

/// Record the rect of a popup shown inside another popup's content.
///
/// Every egui `Popup`/`Area` paints on its own layer, so a click inside a
/// nested popup (context menu, suggestion dropdown) is `clicked_elsewhere` for
/// the ancestor that spawned it: `PopupCloseBehavior::CloseOnClickOutside`
/// would dismiss the whole popup family. Popups nested inside a [`parent_popup`]
/// call this each frame so the parent's outside-click check treats clicks
/// inside them as inside the family.
pub(crate) fn register_nested_popup(ctx: &egui::Context, rect: egui::Rect) {
    let frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| {
        let mut nested = d
            .get_temp::<NestedRects>(nested_rects_id())
            .filter(|n| n.frame == frame)
            .unwrap_or(NestedRects {
                frame,
                rects: Vec::new(),
            });
        nested.rects.push(rect);
        d.insert_temp(nested_rects_id(), nested);
    });
}

/// Show `popup` with `open_bool` state and a nested-popup-aware outside-click
/// close.
///
/// egui's `CloseOnClickOutside` cannot express this: nested popups live on
/// other layers, so clicks inside them read as "outside" and wrongly dismiss
/// the parent. This shows the popup with `PopupCloseBehavior::IgnoreClicks`
/// and instead writes `open = false` only when a click lands outside both the
/// popup's own rect and every rect registered via [`register_nested_popup`]
/// this frame. Escape / `ui.close()` still close it through egui's own
/// handling.
///
/// Open state lives in `open` (caller-owned), not `Memory::popups`: that slot
/// holds a single popup per viewport, so a nested `open_memory` context menu
/// would evict the parent popup it was opened from. [`egui::Popup::is_id_open`]
/// / [`egui::Popup::close_all`] therefore do not see it.
fn parent_popup<'a, R>(
    popup: egui::Popup<'a>,
    open: &'a mut bool,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<InnerResponse<R>> {
    let ctx = popup.ctx().clone();
    let popup_id = popup.get_id();
    // Same guard egui applies for CloseOnClickOutside: the click that opened
    // the popup must not immediately close it again.
    let was_open_last_frame = ctx.read_response(popup_id).is_some();
    let inner = popup
        .open_bool(open)
        .close_behavior(PopupCloseBehavior::IgnoreClicks)
        .show(add_contents)?;
    let click_pos = ctx.input(|i| {
        if i.pointer.any_click() {
            i.pointer.interact_pos()
        } else {
            None
        }
    });
    if let (true, Some(pos)) = (was_open_last_frame, click_pos) {
        let in_nested = nested_rects(&ctx).iter().any(|r| r.contains(pos));
        if !inner.response.rect.contains(pos) && !in_nested {
            *open = false;
        }
    }
    Some(inner)
}

/// [`parent_popup`] hanging from `button`, styled and laid out like a menu, and
/// toggled through `open` (sort menus whose rows open their own popups).
pub(crate) fn button_parent_popup<R>(
    button: &egui::Response,
    id: egui::Id,
    open: &mut bool,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<InnerResponse<R>> {
    parent_popup(
        egui::Popup::new(
            id,
            button.ctx.clone(),
            PopupAnchor::ParentRect(button.rect),
            button.layer_id,
        )
        .kind(egui::PopupKind::Popup)
        .layout(egui::Layout::top_down_justified(egui::Align::Min))
        .style(egui::containers::menu::menu_style),
        open,
        add_contents,
    )
}

/// Leaf popup opened by an icon button (`button`), toggled through `open`.
///
/// Prefers sitting above the button, right-aligned (footer floats sit at the
/// bottom-right), and closes on a click outside it. Content that opens further
/// popups needs [`parent_popup`] instead.
pub(crate) fn button_popup<R>(
    button: &egui::Response,
    id: egui::Id,
    open: &mut bool,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    egui::Popup::from_response(button)
        .id(id)
        .kind(egui::PopupKind::Popup)
        .align(RectAlign::TOP_END)
        .align_alternatives(&[RectAlign::TOP_START, RectAlign::TOP, RectAlign::LEFT_END])
        .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
        .open_bool(open)
        .show(add_contents)
        .map(|r| r.inner)
}

/// Read-only tip pinned with its `pivot` corner at `pos`, above other layers
/// and ignoring the pointer (cursor readouts, a hovered mark's details).
pub(crate) fn pinned_tip<R>(
    ctx: &egui::Context,
    id: egui::Id,
    pos: egui::Pos2,
    pivot: egui::Align2,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    egui::Area::new(id)
        .order(egui::Order::Foreground)
        .pivot(pivot)
        .fixed_pos(pos)
        .interactable(false)
        .show(ctx, |ui| {
            crate::theme::popup_frame(ui).show(ui, add_contents).inner
        })
        .inner
}

/// Suggestion dropdown under a text field (`anchor` on `layer`), open while
/// the caller shows it. Alignment is locked below the field: flipping
/// above/below while the height settles makes short lists flicker. Registered
/// as nested so a suggestion click keeps any [`parent_popup`] host open.
pub(crate) fn suggestion_popup<R>(
    ctx: &egui::Context,
    id: egui::Id,
    anchor: impl Into<PopupAnchor>,
    layer: egui::LayerId,
    width: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    let shown = egui::Popup::new(id, ctx.clone(), anchor, layer)
        .align(RectAlign::BOTTOM_START)
        .align_alternatives(&[])
        .close_behavior(PopupCloseBehavior::IgnoreClicks)
        .width(width)
        .open(true)
        .show(|ui| {
            ui.set_min_width(width);
            add_contents(ui)
        })?;
    register_nested_popup(ctx, shown.response.rect);
    Some(shown.inner)
}

/// [`suggestion_popup`] under `field` with a scrolling body capped at
/// [`SUGGEST_POPUP_MAX_H`].
pub(crate) fn suggestion_list_popup(
    field: &egui::Response,
    id: egui::Id,
    width: f32,
    add_rows: impl FnOnce(&mut egui::Ui),
) {
    let max_height = SUGGEST_POPUP_MAX_H;
    suggestion_popup(&field.ctx, id, field, field.layer_id, width, |ui| {
        ui.set_max_height(max_height);
        crate::layout::show_dialog_scroll_mod(
            ui,
            width,
            max_height,
            |s| s,
            |ui| {
                ui.set_max_width(width);
                add_rows(ui);
            },
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_tip_hangs_from_its_pivot_on_the_foreground() {
        let ctx = egui::Context::default();
        let id = egui::Id::new("tip");
        let pos = egui::pos2(200.0, 150.0);
        for _ in 0..2 {
            ctx.run_ui(Default::default(), |ui| {
                pinned_tip(ui.ctx(), id, pos, egui::Align2::CENTER_BOTTOM, |ui| {
                    ui.label("tip");
                });
            })
            .drop_without_applying_deltas();
        }
        let rect = ctx.memory(|m| m.area_rect(id)).expect("tip area shown");
        assert!((rect.center_bottom() - pos).length() < 0.5, "{rect:?}");
        assert_eq!(
            ctx.memory(|m| m.layer_ids().find(|l| l.id == id).map(|l| l.order)),
            Some(egui::Order::Foreground)
        );
    }

    #[test]
    fn nested_rects_from_an_earlier_frame_are_dropped() {
        let ctx = egui::Context::default();
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::Vec2::splat(10.0));
        crate::widgets::test_util::paint(&ctx, egui::RawInput::default(), |ui| {
            register_nested_popup(ui.ctx(), rect);
            register_nested_popup(ui.ctx(), rect);
            assert_eq!(nested_rects(ui.ctx()).len(), 2);
        });
        crate::widgets::test_util::paint(&ctx, egui::RawInput::default(), |ui| {
            assert!(nested_rects(ui.ctx()).is_empty());
            register_nested_popup(ui.ctx(), rect);
            assert_eq!(nested_rects(ui.ctx()).len(), 1);
        });
    }
}
