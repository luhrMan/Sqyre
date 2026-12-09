//! Shared app shell (sqyre-lite layout, condensed): top toolbar + push side
//! panels + central middle. Pure structure; contents are caller-provided.
//! No app/persistence types; callers own collapse state + persistence.

use egui::{Id, Panel, Ui};

/// Default side-panel width; egui `PanelState` remembers resize afterward.
pub(crate) const SIDE_DEFAULT_W: f32 = 200.0;

/// Minimum side-panel width as a fraction of total available width (sqyre-lite).
pub(crate) const MIN_SIDE_FRAC: f32 = 0.15;
/// Maximum side-panel width as a fraction of total available width (sqyre-lite).
pub(crate) const MAX_SIDE_FRAC: f32 = 0.35;

/// **The** collapsible, resizable side panel. `panel` is `Panel::left/right`.
///
/// Modular three-part body: optional panel-local top bar, middle list/content,
/// optional bottom bar. Width clamped to [`MIN_SIDE_FRAC`]..=[`MAX_SIDE_FRAC`]
/// of `total_width`. `total_width` is the full width available to the shell
/// before any side panels are added.
pub(crate) fn sqyre_side_panel<'a, A>(
    ui: &mut Ui,
    panel: Panel,
    is_expanded: &mut bool,
    app: &mut A,
    slots: PanelSlots<'a, A>,
    total_width: f32,
) {
    let PanelSlots {
        add_top,
        add_middle,
        add_bottom,
    } = slots;
    panel
        .default_size(SIDE_DEFAULT_W)
        .resizable(true)
        .min_size(total_width * MIN_SIDE_FRAC)
        .max_size(total_width * MAX_SIDE_FRAC)
        .frame(egui::Frame::side_top_panel(ui.style()))
        .show_collapsible(ui, is_expanded, |ui| {
            if let Some(add_top) = add_top {
                egui::Panel::top(ui.id().with("panel_top")).show(ui, |ui| add_top(ui, app));
            }
            if let Some(add_bottom) = add_bottom {
                egui::Panel::bottom(ui.id().with("panel_bottom"))
                    .show(ui, |ui| add_bottom(ui, app));
            }
            // A fixed pane: middle content must not widen the panel's
            // persisted size.
            let (mut middle, _) = fill_pane(ui);
            add_middle(&mut middle, app);
        });
}

/// Claim the rest of `ui` as a fixed pane: a top-down child laid out in
/// exactly that rect and clipped to it, so content neither paints outside
/// nor grows the parent. Returns the child and its rect.
pub(crate) fn fill_pane(ui: &mut Ui) -> (Ui, egui::Rect) {
    let size = ui
        .available_size()
        .max(egui::vec2(1.0, crate::layout::metrics::MIN_SCROLL_BODY_H));
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let child = crate::layout::clipped_child(ui, rect, egui::Layout::top_down(egui::Align::Min));
    (child, rect)
}

/// A page's center body: a [`fill_pane`] scrolled on both axes, rows clamped
/// to the clip. `id_salt` keys the scroll offset. Returns `add_body`'s value
/// and the body rect (anchor for [`float_bottom_right`] actions).
pub(crate) fn page_body<R>(
    ui: &mut Ui,
    id_salt: &str,
    add_body: impl FnOnce(&mut Ui) -> R,
) -> (R, egui::Rect) {
    let (mut body, rect) = fill_pane(ui);
    let inner = crate::layout::show_dialog_scroll_mod(
        &mut body,
        rect.width(),
        rect.height(),
        |s| s.id_salt(id_salt),
        |ui| {
            crate::layout::clamp_row_right_to_clip(ui);
            add_body(ui)
        },
    )
    .inner;
    (inner, rect)
}

type Slot<'a, A> = Box<dyn FnOnce(&mut Ui, &mut A) + 'a>;

/// Modular side-panel content: panel-local top bar + middle + bottom bar.
/// `add_middle` is required; `add_top` / `add_bottom` are optional.
pub struct PanelSlots<'a, A> {
    /// Panel-local top bar (e.g. search + add).
    pub add_top: Option<Slot<'a, A>>,
    /// Middle content (list / body); fills remaining height.
    pub add_middle: Slot<'a, A>,
    /// Bottom bar (e.g. data / status).
    pub add_bottom: Option<Slot<'a, A>>,
}

impl<'a, A> PanelSlots<'a, A> {
    /// No top/bottom bars; just `add_middle`.
    pub fn middle(add_middle: impl FnOnce(&mut Ui, &mut A) + 'a) -> Self {
        Self {
            add_top: None,
            add_middle: Box::new(add_middle),
            add_bottom: None,
        }
    }
}

/// Named top-toolbar slots; replaces a long positional `FnOnce` list.
pub struct ToolbarSlots<'a, A> {
    pub add_brand: Slot<'a, A>,
    pub add_row1: Slot<'a, A>,
    pub add_window_controls: Slot<'a, A>,
    /// Row 2, right of the left-panel toggle: the page tabs.
    pub add_page_tabs: Slot<'a, A>,
    pub add_row2: Slot<'a, A>,
}

impl<'a, A> ToolbarSlots<'a, A> {
    pub fn empty() -> Self {
        Self {
            add_brand: Box::new(|_, _| {}),
            add_row1: Box::new(|_, _| {}),
            add_page_tabs: Box::new(|_, _| {}),
            add_row2: Box::new(|_, _| {}),
            add_window_controls: Box::new(|_, _| {}),
        }
    }
}

/// **The** simplified top toolbar (`Panel::top`, full width, added first; two rows).
///
/// Permanents: `add_brand` (top-left), `add_window_controls` (top-right),
/// frameless panel collapse/expand (row 2 left + right) with the page tabs
/// (`add_page_tabs`) beside the left toggle. **Page-specific
/// widgets populate the middle** of row 1 (`add_row1`) and row 2 (`add_row2`).
/// `id` keys panels + state. Caller owns persistence of `left/right_expanded`.
pub fn sqyre_top_toolbar<'a, A>(
    ui: &mut Ui,
    id: Id,
    left_expanded: &mut bool,
    right_expanded: &mut bool,
    app: &mut A,
    slots: ToolbarSlots<'a, A>,
) {
    let ToolbarSlots {
        add_brand,
        add_row1,
        add_window_controls,
        add_page_tabs,
        add_row2,
    } = slots;
    Panel::top(id.with("toolbar")).show(ui, |ui| {
        ui.vertical(|ui| {
            // Row 1: brand (left) + page widgets (middle) + window controls (right).
            ui.horizontal(|ui| {
                add_brand(ui, app);
                ui.with_layout(
                    egui::Layout::left_to_right(egui::Align::Center)
                        .with_main_align(egui::Align::Center)
                        .with_main_justify(true),
                    |ui| add_row1(ui, app),
                );
                super::align_right(ui, |ui| add_window_controls(ui, app));
            });
            // Row 2: panel collapse left + page tabs + page widgets (middle) +
            // collapse right.
            ui.horizontal(|ui| {
                if ui
                    .add(crate::widgets::Button::icon(
                        if *left_expanded { "◀" } else { "▶" },
                        if *left_expanded {
                            "Collapse left panel"
                        } else {
                            "Expand left panel"
                        },
                    ))
                    .clicked()
                {
                    *left_expanded = !*left_expanded;
                }
                add_page_tabs(ui, app);
                ui.with_layout(
                    egui::Layout::left_to_right(egui::Align::Center)
                        .with_main_align(egui::Align::Center)
                        .with_main_justify(true),
                    |ui| add_row2(ui, app),
                );
                super::align_right(ui, |ui| {
                    // Keep symmetric trailing space; right toggle must not sit
                    // flush against the right edge like the left toggle's inset.
                    ui.add_space(ui.spacing().item_spacing.x);
                    if ui
                        .add(crate::widgets::Button::icon(
                            if *right_expanded { "▶" } else { "◀" },
                            if *right_expanded {
                                "Collapse right panel"
                            } else {
                                "Expand right panel"
                            },
                        ))
                        .clicked()
                    {
                        *right_expanded = !*right_expanded;
                    }
                });
            });
        });
    });
}

/// Named one-page shell slots; replaces a long positional `FnOnce` list.
pub struct ShellSlots<'a, A> {
    pub toolbar: ToolbarSlots<'a, A>,
    /// Left panel (navigation); modular [`PanelSlots`].
    pub left: PanelSlots<'a, A>,
    /// Right panel; modular [`PanelSlots`].
    pub right: PanelSlots<'a, A>,
    pub add_center: Slot<'a, A>,
    pub add_floating_buttons: Slot<'a, A>,
}

/// What a page's center asks of the shell this frame.
#[must_use]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PageExit {
    #[default]
    Stay,
    /// Leave for the home page (Esc on Settings / Data Editor).
    Back,
}

/// One page of the shell. The shell owns the chrome (brand, window controls,
/// panel collapse, the page tabs in toolbar row 2); a page fills the
/// toolbar middle, both side panels, the center, and the floating buttons.
/// Hosts keep one value per page and hand the visible one to the shell, so
/// adding a page never touches the shell's region code.
pub trait ShellPage<A> {
    /// Middle of toolbar row 1.
    fn toolbar(&self, _ui: &mut Ui, _app: &mut A) {}
    /// The page's status line; the shell paints it after [`Self::toolbar`].
    fn status<'s>(&self, _app: &'s A) -> Option<&'s crate::widgets::status_banner::StatusBanner> {
        None
    }
    /// Left panel: top bar, middle, and the bottom bar of buttons that switch
    /// this page's views (none when the page has one view).
    fn left(&self) -> PanelSlots<'static, A>;
    /// Right panel; every page keeps one (empty until the page fills it).
    fn right(&self) -> PanelSlots<'static, A> {
        PanelSlots::middle(|_, _| {})
    }
    /// Center surface; [`PageExit::Back`] leaves the page.
    fn center(&self, ui: &mut Ui, app: &mut A) -> PageExit;
    /// Buttons floating over the center.
    fn floating(&self, _ui: &mut Ui, _app: &mut A) {}
    /// Navigation asked for this page (tab, command, Esc back), even when it
    /// already shows: set up the shell for it.
    fn enter(&self, _app: &mut A) {}
    /// This page's tab was clicked from another page: after [`Self::enter`],
    /// show its home view.
    fn home(&self, _app: &mut A) {}
    /// Another page is now showing: close this page's popups.
    fn leave(&self, _app: &mut A) {}
}

/// Reusable one-page shell: top toolbar + collapsible left + right + central +
/// floating buttons. Each side panel is a modular [`PanelSlots`]. egui persisted
/// state keyed by `id`. Pure structure; contents caller-provided. `app` context
/// threaded to each slot; `left_expanded`/`right_expanded` synced by caller.
pub fn sqyre_main_page<'a, A>(
    ui: &mut Ui,
    id: Id,
    left_expanded: &mut bool,
    right_expanded: &mut bool,
    app: &mut A,
    slots: ShellSlots<'a, A>,
) {
    let ShellSlots {
        toolbar,
        left,
        right,
        add_center,
        add_floating_buttons,
    } = slots;
    sqyre_top_toolbar(ui, id, left_expanded, right_expanded, app, toolbar);
    // Total width before any side panels shrink it; panels clamp to a
    // fraction of it ([`MIN_SIDE_FRAC`]..=[`MAX_SIDE_FRAC`]).
    let total_width = ui.available_width();
    sqyre_side_panel(
        ui,
        Panel::left(id.with("left")),
        left_expanded,
        app,
        left,
        total_width,
    );
    sqyre_side_panel(
        ui,
        Panel::right(id.with("right")),
        right_expanded,
        app,
        right,
        total_width,
    );
    // Pages own their scrolling ([`page_body`], the macro tree's pane).
    egui::CentralPanel::default().show(ui, |ui| {
        add_center(ui, app);
        add_floating_buttons(ui, app);
    });
}

/// Floating control strip pinned inside `rect`'s bottom-right corner — replaces
/// a reserved footer row without consuming layout height. `add_contents` paints
/// right-to-left (first widget at the right edge). Spacing uses egui
/// `window_margin` once for inner padding; no shadow; no outer border — inner
/// controls own their own border state.
///
/// Lists under a floating Save should fill remaining height rather than
/// reserving a dead band — the strip overlays the scroll edge.
pub(crate) fn float_bottom_right(
    ui: &mut Ui,
    rect: egui::Rect,
    add_contents: impl FnOnce(&mut Ui),
) {
    let margin = ui.spacing().window_margin;
    let strip_h = ui.spacing().interact_size.y + f32::from(margin.top) + f32::from(margin.bottom);
    let strip =
        egui::Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - strip_h), rect.max);
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(strip)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    egui::Frame::window(ui.style())
        .shadow(egui::Shadow::NONE)
        .stroke(egui::Stroke::NONE)
        .show(&mut child, add_contents);
}

/// Icon-only tab strip (shell pages, a page's views): frameless buttons with
/// hover + accessible name, `(target, icon, name)` in display order. Returns
/// the clicked other target.
pub fn icon_tabs<P: Copy + PartialEq>(
    ui: &mut Ui,
    targets: &[(P, &str, &str)],
    active: P,
) -> Option<P> {
    let mut clicked = None;
    ui.horizontal(|ui| {
        for &(target, icon, name) in targets {
            let selected = target == active;
            if ui
                .add(crate::widgets::Button::icon(icon, name).selected(selected))
                .clicked()
                && !selected
            {
                clicked = Some(target);
            }
        }
    });
    clicked
}

/// [`icon_tabs`] in sections: a separator between groups, wrapping onto more
/// rows when the strip is narrower than the buttons. Returns the clicked other
/// target.
pub fn icon_tab_groups<'t, P: Copy + PartialEq + 't>(
    ui: &mut Ui,
    groups: impl IntoIterator<Item = &'t [(P, &'t str, &'t str)]>,
    active: P,
) -> Option<P> {
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        for (i, group) in groups.into_iter().enumerate() {
            if i > 0 {
                ui.separator();
            }
            for &(target, icon, name) in group {
                let selected = target == active;
                if ui
                    .add(crate::widgets::Button::icon(icon, name).selected(selected))
                    .clicked()
                    && !selected
                {
                    clicked = Some(target);
                }
            }
        }
    });
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn side_frac_limits_are_15_percent_to_35_percent() {
        assert!((MIN_SIDE_FRAC - 0.15).abs() < f32::EPSILON);
        assert!((MAX_SIDE_FRAC - 0.35).abs() < f32::EPSILON);
    }

    #[test]
    fn side_panel_width_clamps_to_max_frac_of_total() {
        let ctx = egui::Context::default();
        let screen = crate::widgets::test_util::screen(300.0, 400.0);
        let total_width = 300.0;
        let mut observed = 0.0_f32;
        let mut app = ();
        crate::widgets::test_util::paint(&ctx, crate::widgets::test_util::input(screen), |ui| {
            sqyre_side_panel(
                ui,
                Panel::left(Id::new("t")),
                &mut true,
                &mut app,
                PanelSlots::middle(|ui, _| {
                    observed = ui.max_rect().width();
                }),
                total_width,
            );
        });
        // default 200px would exceed 35% of 300; clamped to max.
        assert!(
            observed <= total_width * MAX_SIDE_FRAC + 1.0,
            "panel width {observed} exceeded 35% of {total_width}"
        );
        assert!(
            observed > total_width * MIN_SIDE_FRAC,
            "panel too narrow: {observed}"
        );
    }

    /// Wide middle content is clipped to the side panel and cannot grow it.
    #[test]
    fn side_panel_middle_is_a_clipped_fixed_pane() {
        let ctx = egui::Context::default();
        let screen = crate::widgets::test_util::screen(1000.0, 400.0);
        let mut clip = egui::Rect::NOTHING;
        for _ in 0..2 {
            crate::widgets::test_util::paint(
                &ctx,
                crate::widgets::test_util::input(screen),
                |ui| {
                    sqyre_side_panel(
                        ui,
                        Panel::left(Id::new("t")),
                        &mut true,
                        &mut (),
                        PanelSlots::middle(|ui, _| {
                            clip = ui.clip_rect();
                            ui.allocate_space(egui::vec2(5000.0, 10.0));
                        }),
                        1000.0,
                    );
                },
            );
        }
        assert!(
            clip.width() <= SIDE_DEFAULT_W + 1.0,
            "middle clip {clip:?} wider than the panel"
        );
    }

    /// Tall page content scrolls inside the body rect instead of growing it.
    #[test]
    fn page_body_scrolls_tall_content_inside_its_rect() {
        let ctx = egui::Context::default();
        let screen = crate::widgets::test_util::screen(400.0, 300.0);
        let mut body = egui::Rect::NOTHING;
        let mut clip = egui::Rect::NOTHING;
        crate::widgets::test_util::paint(&ctx, crate::widgets::test_util::input(screen), |ui| {
            body = page_body(ui, "t", |ui| {
                clip = ui.clip_rect();
                ui.allocate_space(egui::vec2(10.0, 5000.0));
            })
            .1;
        });
        assert!(body.height() <= screen.height(), "body {body:?}");
        assert!(
            body.contains_rect(clip),
            "clip {clip:?} outside body {body:?}"
        );
    }

    #[test]
    fn right_panel_toggle_has_trailing_space() {
        let ctx = egui::Context::default();
        let screen = crate::widgets::test_util::screen(1000.0, 700.0);
        let mut left = true;
        let mut right = true;
        let mut app = ();
        let out = crate::widgets::test_util::paint(
            &ctx,
            crate::widgets::test_util::input(screen),
            |ui| {
                sqyre_main_page(
                    ui,
                    Id::new("t"),
                    &mut left,
                    &mut right,
                    &mut app,
                    ShellSlots {
                        toolbar: ToolbarSlots::empty(),
                        left: PanelSlots::middle(|_, _| {}),
                        right: PanelSlots::middle(|_, _| {}),
                        add_center: Box::new(|_, _| {}),
                        add_floating_buttons: Box::new(|_, _| {}),
                    },
                );
            },
        );
        let mut right_toggle_max_x = f32::MIN;
        let mut left_toggle_min_x = f32::MAX;
        for clipped in &out {
            if let egui::Shape::Text(t) = &clipped.shape {
                let r = t.galley.text();
                if r == "\u{25B6}" || r == "▶" {
                    right_toggle_max_x =
                        right_toggle_max_x.max(clipped.shape.visual_bounding_rect().right());
                }
                if r == "\u{25C0}" || r == "◀" {
                    left_toggle_min_x =
                        left_toggle_min_x.min(clipped.shape.visual_bounding_rect().left());
                }
            }
        }
        assert!(right_toggle_max_x > f32::MIN, "right toggle rendered");
        assert!(
            screen.right() - right_toggle_max_x > 0.5,
            "right toggle flush with right edge: max_x={right_toggle_max_x} screen={}",
            screen.right()
        );
    }

    #[test]
    fn float_bottom_right_has_no_outer_border() {
        let ctx = egui::Context::default();
        let screen = crate::widgets::test_util::screen(200.0, 120.0);
        let out = crate::widgets::test_util::paint(
            &ctx,
            crate::widgets::test_util::input(screen),
            |ui| {
                float_bottom_right(ui, screen, |_ui| {});
            },
        );
        let outer_border = out.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Rect(rect) => rect.stroke.width > 0.0,
            _ => false,
        });
        // Empty contents prove the strip itself adds no bordered frame.
        assert!(!outer_border, "floating strip must not add an outer border");
    }

    #[test]
    fn save_button_focus_does_not_add_second_border() {
        let ctx = egui::Context::default();
        let screen = crate::widgets::test_util::screen(200.0, 120.0);
        let raw_input = || crate::widgets::test_util::input(screen);

        // First frame requests keyboard focus; second frame paints the focused state.
        crate::widgets::test_util::paint(&ctx, raw_input(), |ui| {
            crate::widgets::save_button(ui, "Save", true, false)
                .response
                .request_focus();
        });

        let out = ctx.run_ui(raw_input(), |ui| {
            let _ = crate::widgets::save_button(ui, "Save", true, false);
        });
        let bordered_rects = out
            .shapes
            .iter()
            .filter(|clipped| match &clipped.shape {
                egui::Shape::Rect(rect) => rect.stroke.width > 0.0,
                _ => false,
            })
            .count();
        out.drop_without_applying_deltas();

        assert_eq!(
            bordered_rects, 1,
            "focused dirty action should paint one border: focus ring, not accent stroke + focus ring"
        );
    }
}
