#![deny(clippy::wildcard_enum_match_arm)]

//! Surfaces over egui's own containers (I18): every surface is a
//! [`Surface`] whose kind, derived from what opened it, picks the
//! egui container that does its opening, closing, keys, layer order
//! and size — the plain container used as egui ships it, with nothing
//! beside it. This module is the only one that names raw egui
//! containers; behaviour egui already gives needs no rule or test of
//! ours (owner, 2026-12-12). What Sqyre decides is which kind a thing
//! is, and how far it stays from the window's edges (`surfaces.md`).

use std::iter::once;

use sqyre_theme::{Line, SURFACE_INSET};

/// The four surface kinds, by what opened them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SurfaceKind {
    /// Hovering help, elided text, or an action's view tip.
    Tooltip,
    /// A choice, a suggestion list, a row menu, a button's form.
    Popup,
    /// A command that asks first, or a recorder.
    Prompt,
    /// A node deeper than the right panel.
    Window,
}

/// One surface to show: its kind and what that kind's container
/// needs. Constructors set only what their kind reads, so a surface
/// cannot be built with the wrong container's parts.
pub(crate) struct Surface<'a> {
    kind: SurfaceKind,
    id: Option<egui::Id>,
    title: &'a str,
    anchor: Option<&'a egui::Response>,
    /// A window's open state, for the close button and Esc: the
    /// caller owns it (its view state), egui writes it.
    open: Option<&'a mut bool>,
    /// A context menu's anchor and whether it opens this frame
    /// (a secondary click, or Shift+F10 on the focused row). egui's
    /// Popup state by id keeps it open across frames until a pick
    /// or an outside press closes it.
    context: Option<(egui::PopupAnchor, bool)>,
    /// A popup at the right of its anchor, this far from it, which scrolls
    /// what it holds itself. Any other hangs below.
    beside: Option<f32>,
}

impl<'a> Surface<'a> {
    /// A hover tip on `anchor`, enabled or not: help, elided text, a
    /// view tip, why a control is disabled.
    pub(crate) fn tooltip(anchor: &'a egui::Response) -> Self {
        Self {
            kind: SurfaceKind::Tooltip,
            id: None,
            title: "",
            anchor: Some(anchor),
            open: None,
            context: None,
            beside: None,
        }
    }

    /// A menu popup hanging from `anchor`, keyed by `id`: choices,
    /// suggestions, row menus. Callers pass
    /// `ui.make_persistent_id(path)`, so the path is the egui `Id`.
    pub(crate) fn menu(id: egui::Id, anchor: &'a egui::Response) -> Self {
        Self {
            kind: SurfaceKind::Popup,
            id: Some(id),
            title: "",
            anchor: Some(anchor),
            open: None,
            context: None,
            beside: None,
        }
    }

    /// A popup hanging from its button `anchor` that holds a form or
    /// a picker. `open` is the caller's view state, so a choice list
    /// or a prompt opened from inside stands over it without taking
    /// its place: while one does, presses and Esc are that one's.
    pub(crate) fn form(id: egui::Id, anchor: &'a egui::Response, open: &'a mut bool) -> Self {
        Self {
            kind: SurfaceKind::Popup,
            id: Some(id),
            title: "",
            anchor: Some(anchor),
            open: Some(open),
            context: None,
            beside: None,
        }
    }

    /// A [`Self::form`] that stands beside its `anchor`, an icon of the left
    /// bar, `gap` from it, and holds a list that scrolls itself.
    pub(crate) fn submenu(
        id: egui::Id,
        anchor: &'a egui::Response,
        gap: f32,
        open: &'a mut bool,
    ) -> Self {
        Self {
            beside: Some(gap),
            ..Self::form(id, anchor, open)
        }
    }

    /// A context menu at `anchor` (the pointer for a secondary
    /// click, the row's rect for Shift+F10), opening this frame when
    /// `open_now`. egui's Popup state by `id` keeps it open until a
    /// pick or a press outside closes it.
    pub(crate) fn context_menu(id: egui::Id, anchor: egui::PopupAnchor, open_now: bool) -> Self {
        Self {
            kind: SurfaceKind::Popup,
            id: Some(id),
            title: "",
            anchor: None,
            open: None,
            context: Some((anchor, open_now)),
            beside: None,
        }
    }

    /// A prompt: one untitled blocking question whose body ends in
    /// its buttons (`Modal`; the map's prompts carry no title).
    /// Opening and closing are the caller's state; `show` renders
    /// while called.
    pub(crate) fn prompt(id: egui::Id) -> Self {
        Self {
            kind: SurfaceKind::Prompt,
            id: Some(id),
            title: "",
            anchor: None,
            open: None,
            context: None,
            beside: None,
        }
    }

    /// The recorder's prompt: the same `Modal`, opened by recording.
    /// Every key reaching the UI while it is open is the recorder's
    /// (the bridges own that routing); the surface is its display.
    pub(crate) fn recorder(id: egui::Id) -> Self {
        Self::prompt(id)
    }

    /// A titled window keyed by `id`, for a node deeper than the
    /// right panel.
    pub(crate) fn window(id: egui::Id, title: &'a str) -> Self {
        Self {
            kind: SurfaceKind::Window,
            id: Some(id),
            title,
            anchor: None,
            open: None,
            context: None,
            beside: None,
        }
    }

    /// A closable titled window: `open` is the caller's view state,
    /// written by egui's close button (and Esc while it is top).
    pub(crate) fn window_open(id: egui::Id, title: &'a str, open: &'a mut bool) -> Self {
        Self {
            kind: SurfaceKind::Window,
            id: Some(id),
            title,
            anchor: None,
            open: Some(open),
            context: None,
            beside: None,
        }
    }

    /// Show `contents` in the container this surface's kind picks.
    /// Returns whether it showed this frame.
    #[expect(
        clippy::disallowed_methods,
        reason = "raw egui containers belong to surface/ (a permitted site)"
    )]
    pub(crate) fn show<F: FnOnce(&mut egui::Ui)>(
        &mut self,
        ui: &mut egui::Ui,
        contents: F,
    ) -> bool {
        match self.kind {
            SurfaceKind::Tooltip => {
                let Some(anchor) = self.anchor else {
                    return false;
                };
                // Over a row's menu its tip would cover what is picked.
                let under_menu =
                    anchor.layer_id.order == egui::Order::Background && menu_over_page(ui.ctx());
                // egui has one call for each state of the anchor, and
                // never calls a disabled one hovered.
                let (tooltip, shown) =
                    if anchor.contains_pointer() && finger_rests(ui.ctx()) && !under_menu {
                        (egui::Tooltip::for_widget(anchor), true)
                    } else if anchor.enabled() {
                        (egui::Tooltip::for_enabled(anchor), anchor.hovered())
                    } else {
                        (
                            egui::Tooltip::for_disabled(anchor),
                            anchor.contains_pointer(),
                        )
                    };
                place_tooltip(ui, anchor, tooltip).show(|ui| {
                    // The width guard egui's own hover text sets, so a
                    // long tip never widens past the tooltip width.
                    keep_within(ui, ui.spacing().tooltip_width);
                    contents(ui);
                });
                shown
            }
            SurfaceKind::Popup => {
                let Some(id) = self.id else {
                    return false;
                };
                if let Some((anchor, open_now)) = &self.context {
                    // One opened at the pointer stays where it was opened.
                    let at = egui::Popup::position_of_id(ui.ctx(), id);
                    let anchor = match at.filter(|_| !open_now) {
                        Some(at) => egui::PopupAnchor::Position(at),
                        None => *anchor,
                    };
                    let popup = egui::Popup::new(id, ui.ctx().clone(), anchor, ui.layer_id())
                        .kind(egui::PopupKind::Menu)
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
                    let popup = if anchor == egui::PopupAnchor::PointerFixed {
                        // egui notes where the pointer is as it shows, so
                        // the menu is placed, and seen, from the next pass.
                        ui.ctx().request_repaint();
                        popup.sizing_pass(true)
                    } else {
                        place(popup, 0.0)
                    };
                    let shown = show_placed(
                        popup.open_memory(open_now.then_some(egui::SetOpenCommand::Bool(true))),
                        |ui| {
                            let room = keep_within(ui, f32::INFINITY);
                            scroll_within(ui, room.y, contents);
                        },
                    );
                    note_menu(ui, shown);
                    return shown;
                }
                let Some(anchor) = self.anchor else {
                    return false;
                };
                let cap = content_cap(ui);
                if let Some(open) = self.open.as_deref_mut() {
                    let covered =
                        popup_open(ui.ctx()) || ui.memory(|m| m.top_modal_layer().is_some());
                    let mut stays = *open;
                    let beside = self.beside;
                    let popup = egui::Popup::from_response(anchor).id(id);
                    let popup = match beside {
                        Some(gap) => place_beside_bar(popup, anchor.rect, gap, area(ui.ctx())),
                        None => place(popup, 0.0),
                    };
                    let popup = popup
                        .open_bool(&mut stays)
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
                    let shown = show_placed(popup, |ui| {
                        let Some(gap) = beside else {
                            keep_within(ui, cap);
                            return scroll_to_fit(ui, contents);
                        };
                        let right = area(ui.ctx()).right() - popup_padding(ui).x;
                        keep_within(ui, cap.min(right - anchor.rect.right() - gap));
                        contents(ui);
                    });
                    if !covered {
                        *open = stays;
                    }
                    if shown {
                        // Esc closed it, and does nothing more.
                        ui.input_mut(|i| crate::view::take_key(&mut i.events, egui::Key::Escape));
                    }
                    return shown;
                }
                let under = ui.layer_id().id;
                if egui::Popup::is_id_open(ui.ctx(), under) {
                    return show_over_menu(ui, id, under, anchor, |ui| {
                        keep_within(ui, cap);
                        contents(ui);
                    });
                }
                // What picks closes the menu itself (`close_popups`), so
                // a grid that takes several picks can stay.
                let popup = place(egui::Popup::menu(anchor).id(id), 0.0)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
                let shown = show_placed(popup, |ui| {
                    keep_within(ui, cap);
                    contents(ui);
                });
                if shown {
                    // Esc closed it, and does nothing more.
                    ui.input_mut(|i| crate::view::take_key(&mut i.events, egui::Key::Escape));
                }
                note_menu(ui, shown);
                shown
            }
            SurfaceKind::Prompt => {
                let Some(id) = self.id else {
                    return false;
                };
                // A modal sizes to its content, so content
                // deriving widths from the container feeds back
                // frame after frame (`layout.md`). Cap the
                // content, so every allocation inside is stable
                // whatever the modal does.
                // It stands in the middle of the window, so what fits
                // the surfaces' area is inside it.
                let cap = content_cap(ui);
                egui::Modal::new(id).show(ui.ctx(), |ui| {
                    let room = keep_within(ui, cap);
                    scroll_within(ui, room.y, contents);
                });
                true
            }
            SurfaceKind::Window => {
                let Some(id) = self.id else {
                    return false;
                };
                let mut window = egui::Window::new(self.title)
                    .id(id)
                    .constrain_to(area(ui.ctx()));
                if let Some(open) = self.open.as_deref_mut() {
                    window = window.open(open);
                }
                window.show(ui.ctx(), contents).is_some()
            }
        }
    }
}

/// A menu hanging from `anchor` in the menu `under`, over it: egui keeps
/// one menu open at a time, so this one's state is its own. While it is
/// open, presses and Esc are its, and a pick closes it alone (`Ui::close`).
#[expect(
    clippy::disallowed_methods,
    reason = "raw egui containers belong to surface/ (a permitted site)"
)]
fn show_over_menu(
    ui: &mut egui::Ui,
    id: egui::Id,
    under: egui::Id,
    anchor: &egui::Response,
    contents: impl FnOnce(&mut egui::Ui),
) -> bool {
    use crate::widgets::temp::{set_temp_state, temp_state};
    let key = id.with("over-menu");
    let pass = ui.ctx().cumulative_pass_nr();
    // The pass it was last left open in: it closes with the one under it.
    let last: Option<u64> = temp_state(ui.ctx(), key);
    let was_open = last.is_some_and(|last| last + 1 == pass);
    let mut open = was_open != anchor.clicked();
    if !open {
        return false;
    }
    let popup = place(egui::Popup::menu(anchor).id(id), 0.0)
        .open_bool(&mut open)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
    let shown = show_placed(popup, contents);
    // The one under it leaves the presses of this pass to it.
    egui::containers::menu::MenuState::from_id(ui.ctx(), under, |menu| {
        menu.open_item = Some(id);
    });
    ui.input_mut(|i| crate::view::take_key(&mut i.events, egui::Key::Escape));
    set_temp_state(ui.ctx(), key, open.then_some(pass));
    if !open {
        ui.ctx().request_repaint();
    }
    shown
}

/// Whether another menu stands over the menu `id`.
pub(crate) fn menu_over(ctx: &egui::Context, id: egui::Id) -> bool {
    egui::containers::menu::MenuState::from_id(ctx, id, |menu| menu.open_item.is_some())
}

/// Where a surface may stand: the window without [`SURFACE_INSET`] of its
/// size at each edge (`surfaces.md`).
pub(crate) fn area(ctx: &egui::Context) -> egui::Rect {
    let window = ctx.content_rect();
    window.shrink2(window.size() * SURFACE_INSET)
}

/// What a popup's frame takes around what it holds.
fn popup_padding(ui: &egui::Ui) -> egui::Vec2 {
    egui::Frame::popup(ui.style()).total_margin().sum()
}

/// Keep what a surface's `ui` holds inside the surfaces' [`area`], and no
/// wider than `width`. Returns the room it has.
fn keep_within(ui: &mut egui::Ui, width: f32) -> egui::Vec2 {
    let room = (area(ui.ctx()).size() - popup_padding(ui)).max(egui::Vec2::ZERO);
    let room = egui::vec2(room.x.min(width), room.y);
    // Its last size is no cap for what has grown since.
    ui.set_max_width(room.x);
    ui.set_max_height(room.y);
    room
}

/// How tall what a popup holds may be for it to stand above or below
/// `anchor`, whichever has more room, and cover none of it.
pub(crate) fn height_beside(ui: &egui::Ui, anchor: egui::Rect) -> f32 {
    let area = area(ui.ctx());
    let room = (anchor.top() - area.top()).max(area.bottom() - anchor.bottom());
    room - popup_padding(ui).y
}

/// The places beside its anchor a popup is tried at, `first` and then egui's
/// own.
fn sides(first: egui::RectAlign) -> impl Iterator<Item = egui::RectAlign> {
    let turned = first.symmetries().into_iter();
    once(first)
        .chain(turned)
        .chain(egui::RectAlign::MENU_ALIGNS)
}

/// [`place_from`] the place below its anchor.
fn place(popup: egui::Popup<'_>, gap: f32) -> egui::Popup<'_> {
    let area = area(popup.ctx());
    place_from(egui::RectAlign::BOTTOM_START, popup, gap, area)
}

/// Stand `popup` in `area`, `gap` from its anchor. egui
/// keeps a popup inside the whole window and takes no smaller area for it,
/// so its place is worked out here from its last size, as egui does: the
/// side, from `first` on, where it covers none of its anchor once it is
/// moved inside.
fn place_from(
    first: egui::RectAlign,
    popup: egui::Popup<'_>,
    gap: f32,
    area: egui::Rect,
) -> egui::Popup<'_> {
    let (Some(anchor), Some(size)) = (popup.get_anchor_rect(), popup.get_expected_size()) else {
        // Not shown before: egui sizes it unseen first.
        return popup;
    };
    let last = (area.max - size).max(area.min);
    let inside = |side: egui::RectAlign| {
        let rect = side.align_rect(&anchor, size, gap);
        egui::Rect::from_min_size(rect.min.clamp(area.min, last), size)
    };
    // Touching the anchor's edge covers none of it.
    let touch = Line::Hairline.width() / 2.0;
    let clear = |rect: &egui::Rect| !rect.shrink(touch).intersects(anchor);
    let mut places = sides(first).map(inside);
    let rect = places.find(clear);
    let at = rect.unwrap_or_else(|| inside(first));
    popup
        .at_position(at.min)
        .align(egui::RectAlign::BOTTOM_START)
        .align_alternatives(&[])
        .gap(0.0)
}

/// Stand `popup` in `area` against the left bar, whose side is `gap` from
/// `anchor`: nearer the window's edge than the other surfaces may.
fn place_beside_bar(
    popup: egui::Popup<'_>,
    anchor: egui::Rect,
    gap: f32,
    area: egui::Rect,
) -> egui::Popup<'_> {
    let area = area.with_min_x(anchor.right() + gap);
    place_from(egui::RectAlign::RIGHT_START, popup, gap, area)
}

/// Show a placed `popup`, again when its size changed: it was placed by the
/// last one. Returns whether it showed.
fn show_placed(popup: egui::Popup<'_>, contents: impl FnOnce(&mut egui::Ui)) -> bool {
    let (ctx, last) = (popup.ctx().clone(), popup.get_expected_size());
    let Some(shown) = popup.show(contents) else {
        return false;
    };
    if last != Some(shown.response.rect.size()) {
        ctx.request_repaint();
    }
    true
}

/// [`place`] for a `tooltip` of `anchor`, or [`place_beside_bar`] for one in
/// the left bar. egui hangs a second tip of the same widget from the ones
/// before it, wherever it is told to stand, so only its side is chosen.
fn place_tooltip<'a>(
    ui: &egui::Ui,
    anchor: &egui::Response,
    mut tooltip: egui::Tooltip<'a>,
) -> egui::Tooltip<'a> {
    let ctx = ui.ctx();
    let gap = ui.spacing().item_spacing.y;
    let id = egui::Tooltip::next_tooltip_id(ctx, anchor.id);
    let first = egui::Tooltip::tooltip_id(anchor.id, 0);
    let popup = tooltip.popup.id(id);
    let before = egui::AreaState::load(ctx, first).filter(|_| id != first);
    tooltip.popup = match (before, popup.get_expected_size()) {
        (Some(before), Some(size)) => {
            let (mut area, before) = (area(ctx), before.rect());
            // Under one against the left bar, it is as near the edge.
            area.min.x = area.min.x.min(before.left());
            let side = egui::RectAlign::find_best_align(
                sides(egui::RectAlign::BOTTOM_START),
                area,
                before,
                gap,
                size,
            );
            popup
                .align(side.unwrap_or_default())
                .align_alternatives(&[])
                .gap(gap)
        }
        _ if crate::layout::in_bar(ui) => {
            let gap = crate::layout::bar_gap(ui, anchor.rect);
            // Moved off the bottom edge it would name the icon above.
            let area = area(ctx).union(anchor.rect);
            place_beside_bar(popup, anchor.rect, gap, area)
        }
        _ => place(popup, gap),
    };
    tooltip
}

/// The tallest the scrolling part of a popup or prompt gets: half the
/// surfaces' [`area`]. egui scrolls neither itself.
fn fitted_height(ui: &egui::Ui) -> f32 {
    area(ui.ctx()).height() / 2.0
}

/// A popup's or prompt's `contents`, as tall as they are and scrolling
/// past [`fitted_height`], which what stands above them in the same `ui`
/// takes its part of.
pub(crate) fn scroll_to_fit(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) {
    let above = ui.next_widget_position().y - ui.min_rect().top();
    let height = fitted_height(ui) - above;
    scroll_within(ui, height, contents);
}

/// `contents`, as tall as they are and scrolling past `height`. A scroll
/// area that fills its room would make a surface that sizes to its contents
/// taller every frame.
#[expect(
    clippy::disallowed_methods,
    reason = "raw egui containers belong to surface/ (a permitted site)"
)]
pub(crate) fn scroll_within(ui: &mut egui::Ui, height: f32, contents: impl FnOnce(&mut egui::Ui)) {
    let least = ui.spacing().interact_size.y;
    // It scrolls through the padding under it, which is no part of `height`.
    let under = f32::from(crate::layout::padding_below_at_container_bottom(ui));
    let area = egui::ScrollArea::vertical()
        .max_height(height.max(least) + under)
        .min_scrolled_height(least);
    crate::widgets::list::scroll_at_edge(ui, area, |ui, area| {
        area.show(ui, |ui| {
            crate::widgets::list::fit_to_viewport(ui);
            contents(ui);
        })
    });
}

/// A hover tip on `anchor` that only says `text`. egui's own
/// `on_hover_text` would also describe the widget with it, on top of
/// the accessible name our widgets set.
pub(crate) fn tip(ui: &mut egui::Ui, anchor: &egui::Response, text: impl Into<egui::WidgetText>) {
    Surface::tooltip(anchor).show(ui, |ui| {
        ui.label(text);
    });
}

/// The widest content of a surface that sizes to what it holds: one
/// form row — the field icon, the widest editor, its icon button,
/// gaps — from theme steps.
fn content_cap(ui: &egui::Ui) -> f32 {
    // The field's icon is as wide as a button.
    crate::widgets::pair_cap(ui, 2)
}

/// Close every popup (a pick in a menu closes it, egui's own rule
/// for the next opener).
pub(crate) fn close_popups(ctx: &egui::Context) {
    egui::Popup::close_all(ctx);
}

/// Whether a menu, choice or suggestion list is open.
pub(crate) fn popup_open(ctx: &egui::Context) -> bool {
    egui::Popup::is_any_open(ctx)
}

/// Whether a finger has stayed where it was put down for longer than a
/// tap: the touch screen's hover and right click (`surfaces.md`).
pub(crate) fn finger_rests(ctx: &egui::Context) -> bool {
    let still = ctx.options(|options| options.input_options.max_click_dist);
    ctx.input(|i| {
        let moved = i.pointer.total_drag_delta();
        i.any_touches()
            && i.pointer.is_decidedly_dragging()
            && moved.is_some_and(|moved| moved.length() <= still)
    })
}

/// Where the pass a page menu last showed in is kept.
fn menu_pass_id() -> egui::Id {
    egui::Id::unique("menu-over-page")
}

/// Note a `shown` menu when what opened it is in the page's panels,
/// which are the background layer; every other surface is above it.
fn note_menu(ui: &egui::Ui, shown: bool) {
    if shown && ui.layer_id().order == egui::Order::Background {
        let pass = ui.ctx().cumulative_pass_nr();
        crate::widgets::temp::set_temp_state(ui.ctx(), menu_pass_id(), Some(pass));
    }
}

/// Whether a menu opened from the page's panels showed this pass.
pub(crate) fn menu_over_page(ctx: &egui::Context) -> bool {
    let pass = ctx.cumulative_pass_nr();
    crate::widgets::temp::temp_state::<Option<u64>>(ctx, menu_pass_id()) == Some(pass)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructors_set_their_kind() {
        let ctx = egui::Context::default();
        let mut captured = None;
        let mut captured_id = None;
        ctx.run_ui(egui::RawInput::default(), |ui| {
            captured_id = Some(ui.make_persistent_id("surface-test"));
            captured = Some(ui.label("x"));
        })
        .drop_without_applying_deltas();
        let response = captured.expect("the label's response");
        let id = captured_id.expect("the persistent id");
        assert_eq!(Surface::tooltip(&response).kind, SurfaceKind::Tooltip);
        assert_eq!(Surface::menu(id, &response).kind, SurfaceKind::Popup);
        assert_eq!(Surface::prompt(id).kind, SurfaceKind::Prompt);
        assert_eq!(Surface::recorder(id).kind, SurfaceKind::Prompt);
        assert_eq!(Surface::window(id, "Deep").kind, SurfaceKind::Window);
    }
}
