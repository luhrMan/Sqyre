#![deny(clippy::wildcard_enum_match_arm)]

//! Surfaces over egui's own containers (I18): every surface is a
//! [`Surface`] whose kind, derived from what opened it, picks the
//! egui container that does its opening, closing, keys, layer order
//! and size — the plain container used as egui ships it, with nothing
//! beside it. This module is the only one that names raw egui
//! containers; behaviour egui already gives needs no rule or test of
//! ours (owner, 2026-12-12). What Sqyre decides is which kind a thing
//! is (`surfaces.md`).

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
                // The width guard egui's own hover text sets, so a
                // long tip never widens past the tooltip width.
                let contents = |ui: &mut egui::Ui| {
                    ui.set_max_width(ui.spacing().tooltip_width);
                    contents(ui);
                };
                // Over a row's menu its tip would cover what is picked.
                let under_menu =
                    anchor.layer_id.order == egui::Order::Background && menu_over_page(ui.ctx());
                if anchor.contains_pointer() && finger_rests(ui.ctx()) && !under_menu {
                    egui::Tooltip::for_widget(anchor).show(contents);
                    return true;
                }
                // egui has one call for each state of the anchor, and
                // the other one shows nothing. It never calls a
                // disabled anchor hovered.
                if anchor.enabled() {
                    anchor.clone().on_hover_ui(contents);
                    anchor.hovered()
                } else {
                    anchor.clone().on_disabled_hover_ui(contents);
                    anchor.contains_pointer()
                }
            }
            SurfaceKind::Popup => {
                let Some(id) = self.id else {
                    return false;
                };
                if let Some((anchor, open_now)) = &self.context {
                    let shown = egui::Popup::new(id, ui.ctx().clone(), *anchor, ui.layer_id())
                        .kind(egui::PopupKind::Menu)
                        .open_memory(open_now.then_some(egui::SetOpenCommand::Bool(true)))
                        .show(contents)
                        .is_some();
                    note_menu(ui, shown);
                    return shown;
                }
                let Some(anchor) = self.anchor else {
                    return false;
                };
                let height = fitted_height(ui);
                if let Some(open) = self.open.as_deref_mut() {
                    let covered = egui::Popup::is_any_open(ui.ctx())
                        || ui.memory(|m| m.top_modal_layer().is_some());
                    let cap = content_cap(ui);
                    let mut stays = *open;
                    let shown = egui::Popup::from_response(anchor)
                        .id(id)
                        .open_bool(&mut stays)
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                        .show(|ui| {
                            ui.set_max_width(cap);
                            // The popup's last height would cap a
                            // form that has grown since.
                            ui.set_max_height(height);
                            scroll_to_fit(ui, contents);
                        })
                        .is_some();
                    if !covered {
                        *open = stays;
                    }
                    return shown;
                }
                // What picks closes the menu itself (`close_popups`), so
                // a grid that takes several picks can stay.
                let shown = egui::Popup::menu(anchor)
                    .id(id)
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                    .show(|ui| {
                        scroll_to_fit(ui, contents);
                    })
                    .is_some();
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
                let cap = content_cap(ui);
                let height = ui.ctx().content_rect().height();
                egui::Modal::new(id).show(ui.ctx(), |ui| {
                    ui.set_max_width(cap);
                    // As in a form's popup, its last height is no cap.
                    ui.set_max_height(height);
                    contents(ui);
                });
                true
            }
            SurfaceKind::Window => {
                let Some(id) = self.id else {
                    return false;
                };
                let mut window = egui::Window::new(self.title).id(id);
                if let Some(open) = self.open.as_deref_mut() {
                    window = window.open(open);
                }
                window.show(ui.ctx(), contents).is_some()
            }
        }
    }
}

/// The tallest the scrolling part of a popup or prompt gets: half the
/// window. egui scrolls neither itself.
fn fitted_height(ui: &egui::Ui) -> f32 {
    ui.ctx().content_rect().height() / 2.0
}

/// A popup's or prompt's `contents`, as tall as they are and scrolling
/// past [`fitted_height`]. A scroll area that fills its room would make
/// a surface that sizes to its contents taller every frame.
#[expect(
    clippy::disallowed_methods,
    reason = "raw egui containers belong to surface/ (a permitted site)"
)]
pub(crate) fn scroll_to_fit(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) {
    let area = egui::ScrollArea::vertical().max_height(fitted_height(ui));
    crate::widgets::list::scroll_at_edge(ui, area, |ui, area| area.show(ui, contents));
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
/// form row — the field icon, the widest editor, its icon buttons,
/// gaps — from theme steps.
fn content_cap(ui: &egui::Ui) -> f32 {
    crate::widgets::pair_cap(ui, crate::widgets::FORM_PAIR_BUTTONS)
}

/// Close every popup (a pick in a menu closes it, egui's own rule
/// for the next opener).
pub(crate) fn close_popups(ctx: &egui::Context) {
    egui::Popup::close_all(ctx);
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
