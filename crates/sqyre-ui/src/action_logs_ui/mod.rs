//! Per-action Logs window: filterable text/images, zoomable image viewer,
//! keyboard navigation, follow-while-running, and hover/click "where found"
//! find markers that highlight detections in logged images and on the desktop.

use crate::help::chrome as ht;
use crate::layout::list_nav::{poll_list_nav, step_key, ListNav, Step};
use crate::layout::{ListOrder, ListRow, ListView};
use crate::preview_tooltip::PreviewTooltipCache;
use crate::theme::tokens;
use crate::widgets::image_view::{self, ImageViewTransform};
use egui::{self, ColorImage, Key, Modifiers, TextureHandle, TextureOptions};
use sqyre_domain::ActionId;
use sqyre_ports::{
    lines_for, ActionLogEntry, FindContext, ImageAnnotation, LogFind, LogImage, SharedActionLog,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

mod filter;
use filter::*;

mod finds;
use finds::*;
mod gallery;
use gallery::*;
mod zoom;
use zoom::*;

/// Texture key for a log image (entry index + optional step within an item pipeline).
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum TexKey {
    Entry(usize),
    Step {
        entry: usize,
        step: usize,
    },
    Thumb(usize),
    /// Find-context image shown in a hover tooltip (not otherwise displayed).
    FindCtx {
        entry: usize,
        find: usize,
    },
}

/// Image open in the zoom view (owned so it survives log rotation).
struct ZoomedImage {
    key: TexKey,
    image: LogImage,
}

/// Window-local result: stay open or close. The window follows the macro
/// tree's selection — switching actions happens by clicking the tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogsNav {
    Stay,
    Close,
}

/// Retained textures + interaction state for the open logs window.
#[derive(Default)]
pub struct LogsWindowState {
    action: Option<ActionId>,
    textures: HashMap<TexKey, (usize, TextureHandle)>,
    /// Entry index of the selected [`ActionLogEntry::ItemPipeline`], if any.
    pub(crate) selected_item: Option<usize>,
    zoom: Option<ZoomedImage>,
    zoom_view: ImageViewTransform,
    search: String,
    kinds: KindFilter,
    /// Entry index of the keyboard-focused item card.
    focused_item: Option<usize>,
    scroll_to_focused: bool,
    /// `(entry index, find index)` pinned by click — desktop outline + mark.
    pinned_find: Option<(usize, usize)>,
    /// `(entry index, find index)` hovered last frame — images paint before
    /// find chips, so marks read the previous frame's hover.
    hovered_prev: Option<(usize, usize)>,
    /// Click-inspected mark in the zoom view — its tooltip stays up until
    /// another click or Esc.
    inspect: Option<Inspect>,
    /// Bumped when the log shrinks (cleared / new run): the entry list's id
    /// changes, so section toggles from a run that may reuse "Attempt N"
    /// labels are dropped. Only the latest attempt opens by default.
    generation: u64,
    /// Entry count seen last frame.
    last_len: usize,
    /// Stick the list scroll to the newest entries.
    follow: bool,
}

impl LogsWindowState {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    fn ensure_action(&mut self, action_id: ActionId, is_running: bool) {
        if self.action != Some(action_id) {
            *self = Self {
                action: Some(action_id),
                follow: is_running,
                ..Default::default()
            };
        }
    }

    fn texture(
        &mut self,
        ctx: &egui::Context,
        action_id: ActionId,
        key: TexKey,
        image: &LogImage,
    ) -> Option<TextureHandle> {
        let ptr = Arc::as_ptr(&image.pixels) as usize;
        let size = [image.width as usize, image.height as usize];
        if image.pixels.len() != size[0] * size[1] * 4 {
            return None;
        }
        if let Some((old_ptr, tex)) = self.textures.get_mut(&key) {
            if *old_ptr != ptr {
                let color = ColorImage::from_rgba_unmultiplied(size, &image.pixels);
                tex.set(color, TextureOptions::NEAREST);
                *old_ptr = ptr;
            }
            return Some(tex.clone());
        }
        let color = ColorImage::from_rgba_unmultiplied(size, &image.pixels);
        let name = format!(
            "action-log-{}-{:?}-{}",
            action_id.as_str(),
            key,
            image.label
        );
        let tex = ctx.load_texture(name, color, TextureOptions::NEAREST);
        self.textures.insert(key, (ptr, tex.clone()));
        Some(tex)
    }
}

/// Which action the Logs window shows, and whether its macro is running.
pub struct LogsTarget<'a> {
    pub action_id: ActionId,
    /// Window title.
    pub title: &'a str,
    /// Macro running now: the list follows new entries when Follow is on.
    pub is_running: bool,
}

/// Per-frame inputs the Logs window's painters share.
#[derive(Clone, Copy)]
struct LogsView<'a> {
    /// Keys the window's textures and list ids.
    action_id: ActionId,
    /// The action's log entries this frame.
    entries: &'a [ActionLogEntry],
    /// Live desktop outlines available; otherwise find hovers always carry
    /// the context image.
    outlines_ok: bool,
}

/// Draw the floating Logs window for `target.action_id`.
pub fn show_logs_window(
    ctx: &egui::Context,
    target: LogsTarget<'_>,
    action_log: &SharedActionLog,
    state: &mut LogsWindowState,
    previews: &mut PreviewTooltipCache,
) -> LogsNav {
    let LogsTarget {
        action_id,
        title,
        is_running,
    } = target;
    state.ensure_action(action_id, is_running);
    let entries = action_log.entries_for(action_id);
    if entries.len() < state.last_len {
        state.generation = state.generation.wrapping_add(1);
    }
    state.last_len = entries.len();
    let q = crate::text::Query::new(&state.search);
    let visible: Vec<usize> = (0..entries.len())
        .filter(|&i| entry_matches(&entries[i], q, &state.kinds))
        .collect();
    let items = item_indices(&entries, q, &state.kinds);

    // Drop snapshot indices whose entries rotated out of the (capped) log.
    if let Some(sel) = state.selected_item {
        if !matches!(entries.get(sel), Some(ActionLogEntry::ItemPipeline { .. })) {
            state.selected_item = None;
        }
    }
    if let Some(f) = state.focused_item {
        if !items.contains(&f) {
            state.focused_item = None;
        }
    }
    if let Some(loc) = state.pinned_find {
        if find_at(&entries, loc).is_none() {
            state.pinned_find = None;
        }
    }
    if let Some(loc) = state.hovered_prev {
        if find_at(&entries, loc).is_none() {
            state.hovered_prev = None;
        }
    }

    let counts = counts_text(&entries, &visible);
    let outlines_ok = previews.desktop_outlines_supported();
    let view = LogsView {
        action_id,
        entries: &entries,
        outlines_ok,
    };
    let mut nav = LogsNav::Stay;
    let mut open = true;
    let mut hovered_now: Option<(usize, usize)> = None;
    let id = egui::Id::new(("sqyre_logs", action_id.as_str()));
    // Esc cascade lives in the body (inspect → zoom → detail → search → close).
    crate::layout::show_floater(
        ctx,
        crate::layout::FloaterOpts::panel(title, id, &mut open, [420.0, 280.0], [640.0, 560.0]),
        |ui| {
            // ── Toolbar ─────────────────────────────────────────────────────
            ui.horizontal(|ui| {
                if ui
                    .add(crate::widgets::Button::text("Copy text").tip(ht::LOGS_COPY_FILTERED))
                    .clicked()
                {
                    let filtered: Vec<ActionLogEntry> =
                        visible.iter().map(|&i| entries[i].clone()).collect();
                    ui.ctx().copy_text(lines_for(&filtered).join("\n"));
                }
                if ui
                    .add(crate::widgets::Button::clear(
                        "Clear this action's log entries",
                    ))
                    .clicked()
                {
                    action_log.clear_for(action_id);
                }
                ui.add(crate::widgets::IconToggle::new(
                    &mut state.follow,
                    "Keep scrolled to the newest entries while the macro runs",
                    egui_phosphor::regular::ARROW_DOWN,
                    egui_phosphor::fill::ARROW_DOWN,
                ));
                // Title-bar ✕ + Esc close this window — no painted Close twin.
                ui.weak(&counts);
            });

            // ── Search + kind toggles ───────────────────────────────────────
            let search_out = crate::widgets::search_row(
                ui,
                &mut state.search,
                crate::widgets::SearchFieldOpts {
                    hint: "Filter logs…  ( / )",
                    clearable: true,
                    stable_id: Some(egui::Id::new("action_logs_search")),
                    shortcuts: true,
                    ..Default::default()
                },
                None,
            );
            let search_resp = search_out.response;
            ui.horizontal(|ui| {
                if ui
                    .add(crate::widgets::Button::chip("Text", state.kinds.text))
                    .clicked()
                {
                    state.kinds.text = !state.kinds.text;
                }
                if ui
                    .add(crate::widgets::Button::chip("Images", state.kinds.images))
                    .clicked()
                {
                    state.kinds.images = !state.kinds.images;
                }
                if ui
                    .add(crate::widgets::Button::chip("Items", state.kinds.items))
                    .clicked()
                {
                    state.kinds.items = !state.kinds.items;
                }
            });
            crate::layout::section_separator(ui);

            // ── Keys (top-layer only) ───────────────────────────────────────
            let top = crate::layout::focus_nav::is_top_layer(ui.ctx(), ui.layer_id());
            if top
                && !search_resp.has_focus()
                && state.zoom.is_none()
                && state.selected_item.is_none()
            {
                match poll_list_nav(ui) {
                    Some(ListNav::Step(step)) => {
                        state.focused_item = step_key(&items, state.focused_item.as_ref(), step);
                        state.scroll_to_focused = true;
                    }
                    Some(ListNav::Activate) => {
                        if let Some(f) = state.focused_item {
                            state.selected_item = Some(f);
                        }
                    }
                    None => {}
                }
            }

            // ── Esc cascade: inspect tip → zoom → detail → search → unpin → close
            if crate::widgets::consume_escape(ui) {
                if state.inspect.is_some() {
                    state.inspect = None;
                } else if state.zoom.is_some() {
                    state.zoom = None;
                } else if state.selected_item.is_some() {
                    state.selected_item = None;
                } else if search_resp.has_focus() || !state.search.is_empty() {
                    state.search.clear();
                    search_resp.surrender_focus();
                } else if state.pinned_find.is_some() {
                    state.pinned_find = None;
                } else {
                    nav = LogsNav::Close;
                }
            }

            // ── Body ────────────────────────────────────────────────────────
            let list_h = crate::layout::popup_scroll_max_height(ui, 0.0);
            if state.zoom.is_some() {
                show_zoom_view(ui, action_id, state, &entries, list_h, top);
            } else {
                let list_w = crate::layout::visible_width(ui);
                let stick = state.follow && is_running;
                crate::layout::show_dialog_scroll_mod(
                    ui,
                    list_w,
                    list_h,
                    |s| s.stick_to_bottom(stick),
                    |ui| {
                        ui.set_max_width(list_w);
                        if entries.is_empty() {
                            crate::widgets::empty_state(
                                ui,
                                "No logs yet",
                                Some("Run the macro to see entries here."),
                                None,
                                None,
                            );
                        } else if let Some(sel) = state.selected_item {
                            show_item_detail(ui, view, state, &items, sel, &mut hovered_now);
                        } else {
                            show_list(ui, view, state, &visible, &mut hovered_now);
                        }
                    },
                );
            }

            // ── Desktop outline feed (hover wins over pinned) ───────────────
            if outlines_ok {
                if let Some(loc) = hovered_now {
                    if let Some(f) = find_at(&entries, loc) {
                        previews.request_outline_abs_hover(f.screen);
                    }
                } else if let Some(loc) = state.pinned_find {
                    if let Some(f) = find_at(&entries, loc) {
                        previews.request_outline_abs(f.screen);
                    }
                }
            }
            state.hovered_prev = hovered_now;
        },
    );

    if !open && nav == LogsNav::Stay {
        nav = LogsNav::Close;
    }
    nav
}

/// A row of the entry list.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum LogKey {
    /// Entry index (text line, image, or a finds line).
    Entry(usize),
    /// `(entry index, find index)` — one find under a finds line.
    Find(usize, usize),
}

/// Group path per section chunk: the label, `/` kept flat and repeats made
/// unique. The leading chunk is "Start" when sections follow, else ungrouped.
fn section_paths(chunks: &[SectionChunk<'_>]) -> Vec<Option<String>> {
    let sectioned = chunks.iter().any(|c| c.label.is_some());
    let mut seen: Vec<String> = Vec::new();
    chunks
        .iter()
        .map(|c| {
            let base = match c.label {
                Some(label) => label.replace('/', "∕"),
                None if sectioned => "Start".to_owned(),
                None => return None,
            };
            let mut path = base.clone();
            let mut n = 2;
            while seen.contains(&path) {
                path = format!("{base} ({n})");
                n += 1;
            }
            seen.push(path.clone());
            Some(path)
        })
        .collect()
}

fn show_list(
    ui: &mut egui::Ui,
    view: LogsView<'_>,
    state: &mut LogsWindowState,
    visible: &[usize],
    hovered_now: &mut Option<(usize, usize)>,
) {
    let LogsView {
        action_id, entries, ..
    } = view;
    if visible.is_empty() {
        crate::widgets::list_vacancy(ui, crate::text::Query::new(&state.search), 0, "entries");
        return;
    }
    let chunks = section_chunks(entries, visible);
    let paths = section_paths(&chunks);
    let mut rows: Vec<ListRow<LogKey>> = Vec::new();
    let mut pending_items: Vec<(usize, &ActionLogEntry)> = Vec::new();
    for (chunk, path) in chunks.iter().zip(&paths) {
        let mut push = |row: ListRow<LogKey>| {
            rows.push(match path {
                Some(p) => row.group(p.clone()),
                None => row,
            });
        };
        for &i in &chunk.indices {
            match &entries[i] {
                ActionLogEntry::Text(line) => push(ListRow::new(LogKey::Entry(i), line.clone())),
                ActionLogEntry::Section(_) => {}
                ActionLogEntry::Image(img) => push(
                    ListRow::new(LogKey::Entry(i), img.label.clone())
                        .trailing(format!("{}×{}", img.width, img.height)),
                ),
                ActionLogEntry::ItemPipeline { .. } => pending_items.push((i, &entries[i])),
                ActionLogEntry::Finds { text, finds } => {
                    push(ListRow::new(LogKey::Entry(i), text.clone()));
                    for (fi, f) in finds.iter().enumerate() {
                        push(ListRow::new(LogKey::Find(i, fi), f.label.clone()));
                    }
                }
            }
        }
    }
    // The latest attempt (and the lead-in before any attempt) open by default.
    let open: Vec<String> = paths
        .iter()
        .flatten()
        .filter(|p| p.as_str() == "Start")
        .chain(paths.iter().rev().flatten().find(|p| p.as_str() != "Start"))
        .cloned()
        .collect();

    if !rows.is_empty() {
        let pinned = state.pinned_find.map(|(e, f)| LogKey::Find(e, f));
        let generation = state.generation;
        let cell = RefCell::new((&mut *state, &mut *hovered_now));
        let out = ListView::<LogKey>::new(
            egui::Id::new(("action_log_entries", action_id.as_str())).with(generation),
            "entries",
        )
        .order(ListOrder::Given)
        .groups_open(false)
        .open_groups(open)
        .fit_content(true)
        .selected(pinned)
        .row_leading(|ui, key, row_h| {
            let (state, _) = &mut *cell.borrow_mut();
            paint_log_leading(ui, action_id, state, entries, *key, row_h);
        })
        .row_hover(|ui, resp, key| {
            let (state, hovered) = &mut *cell.borrow_mut();
            log_row_hover(ui, view, state, resp, *key, hovered);
        })
        .show(ui, &rows);
        let state = cell.into_inner().0;
        match out.clicked {
            Some(LogKey::Find(e, f)) => {
                state.pinned_find = (state.pinned_find != Some((e, f))).then_some((e, f));
            }
            Some(LogKey::Entry(i)) => {
                if let Some(ActionLogEntry::Image(img)) = entries.get(i) {
                    state.zoom = Some(ZoomedImage {
                        key: TexKey::Entry(i),
                        image: img.clone(),
                    });
                    state.zoom_view.reset();
                    state.inspect = None;
                }
            }
            None => {}
        }
    }
    flush_item_gallery(ui, action_id, state, &mut pending_items);
}

/// Leading cell: an image thumbnail with its marks, or the row icon.
fn paint_log_leading(
    ui: &mut egui::Ui,
    action_id: ActionId,
    state: &mut LogsWindowState,
    entries: &[ActionLogEntry],
    key: LogKey,
    row_h: f32,
) {
    let icon = match (
        key,
        entries.get(match key {
            LogKey::Entry(i) | LogKey::Find(i, _) => i,
        }),
    ) {
        (LogKey::Entry(i), Some(ActionLogEntry::Image(img))) => {
            let side = (row_h - 4.0).max(1.0);
            let (rect, _) =
                ui.allocate_exact_size(egui::vec2(side * 1.5, side), egui::Sense::hover());
            match state.texture(ui.ctx(), action_id, TexKey::Entry(i), img) {
                Some(tex) => {
                    let [tw, th] = tex.size();
                    let disp = egui::Rect::from_center_size(
                        rect.center(),
                        image_view::fit_in_box(tw as f32, th as f32, rect.width(), rect.height()),
                    );
                    image_view::paint_checkerboard(
                        ui.painter(),
                        disp,
                        0.0,
                        image_view::CheckerboardEdge::Outset,
                    );
                    ui.painter().image(
                        tex.id(),
                        disp,
                        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                        egui::Color32::WHITE,
                    );
                    stroke_marks(
                        ui.painter(),
                        disp,
                        img,
                        &mark_rects(entries, img),
                        &find_marks_for_image(entries, state, img),
                    );
                }
                None => {
                    let _ = crate::widgets::status_icon(
                        ui,
                        crate::widgets::Severity::Error,
                        "Image unavailable",
                    );
                }
            }
            return;
        }
        (LogKey::Entry(_), Some(ActionLogEntry::Finds { .. })) => {
            egui_phosphor::regular::MAGNIFYING_GLASS
        }
        (LogKey::Find(..), _) => egui_phosphor::regular::CROSSHAIR,
        _ => return,
    };
    ui.add(egui::Label::new(icon).selectable(false));
}

/// Row hover: a find reports itself (desktop outline, marks) and shows its
/// context; an image shows a larger preview with its marks.
fn log_row_hover(
    ui: &mut egui::Ui,
    view: LogsView<'_>,
    state: &mut LogsWindowState,
    resp: &egui::Response,
    key: LogKey,
    hovered_now: &mut Option<(usize, usize)>,
) {
    let LogsView {
        action_id, entries, ..
    } = view;
    match key {
        LogKey::Find(e, f) => {
            let Some(find) = find_at(entries, (e, f)) else {
                return;
            };
            if resp.hovered() {
                *hovered_now = Some((e, f));
            }
            resp.clone().on_hover_ui(|ui| {
                find_hover_ui(ui, view, state, (e, f), find, true);
            });
        }
        LogKey::Entry(i) => {
            if let Some(ActionLogEntry::Image(img)) = entries.get(i) {
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                resp.clone().on_hover_ui(|ui| {
                    if let Some(tex) = state.texture(ui.ctx(), action_id, TexKey::Entry(i), img) {
                        paint_hover_image(
                            ui,
                            &tex,
                            img,
                            &mark_rects(entries, img),
                            &find_marks_for_image(entries, state, img),
                        );
                    }
                    ui.weak(ht::LOGS_ZOOM_TIP);
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::{item_gallery_metrics, CARD_GAP, CARD_MAX, CARD_MIN};

    fn entries() -> Vec<ActionLogEntry> {
        let img = LogImage::from_rgba("Capture".into(), 2, 2, vec![255; 16]).expect("2×2 rgba");
        vec![
            ActionLogEntry::Section("Attempt 1".into()),
            ActionLogEntry::Text("first try".into()),
            ActionLogEntry::Section("Attempt 2".into()),
            ActionLogEntry::Image(img),
            ActionLogEntry::Finds {
                text: "2 found".into(),
                finds: vec![LogFind {
                    label: "Find #1".into(),
                    detail: None,
                    screen: (1, 2, 3, 4),
                    context: None,
                }],
            },
        ]
    }

    fn list_harness() -> egui_kittest::Harness<'static, LogsWindowState> {
        let entries = entries();
        let visible: Vec<usize> = (0..entries.len()).collect();
        let action_id = ActionId::new();
        crate::widgets::test_util::harness_ui(
            egui::vec2(360.0, 300.0),
            move |ui, state: &mut LogsWindowState| {
                let mut hovered = None;
                let view = LogsView {
                    action_id,
                    entries: &entries,
                    outlines_ok: true,
                };
                show_list(ui, view, state, &visible, &mut hovered);
            },
            LogsWindowState::default(),
        )
    }

    /// An image with one OCR annotation and one find whose context it is.
    fn marked_image_entries() -> Vec<ActionLogEntry> {
        let mut img = LogImage::from_rgba("Capture".into(), 8, 8, vec![255; 256]).expect("8×8");
        img.annotations.push(ImageAnnotation {
            rect: (0, 0, 4, 4),
            label: "word".into(),
            screen: (0, 0, 4, 4),
        });
        let context = FindContext::Image {
            image: Arc::new(img.clone()),
            rect: (4, 4, 8, 8),
        };
        vec![
            ActionLogEntry::Image(img),
            ActionLogEntry::Finds {
                text: "1 found".into(),
                finds: vec![LogFind {
                    label: "Find #1".into(),
                    detail: None,
                    screen: (4, 4, 8, 8),
                    context: Some(context),
                }],
            },
        ]
    }

    /// Stroked rects in `shapes` drawn with `color`.
    fn strokes_in(shapes: &[egui::epaint::ClippedShape], color: egui::Color32) -> usize {
        shapes
            .iter()
            .filter(|c| {
                matches!(&c.shape, egui::Shape::Rect(r) if r.stroke.width > 0.0 && r.stroke.color == color)
            })
            .count()
    }

    #[test]
    fn image_row_strokes_every_mark_and_highlights_the_hot_find() {
        use crate::widgets::test_util::{input, paint, screen};
        let entries = marked_image_entries();
        let action_id = ActionId::new();
        let ctx = egui::Context::default();
        let mut state = LogsWindowState::default();
        let frame = |state: &mut LogsWindowState| {
            paint(&ctx, input(screen(200.0, 100.0)), |ui| {
                paint_log_leading(ui, action_id, state, &entries, LogKey::Entry(0), 60.0);
            })
        };
        let rest = tokens().image_mark_stroke().color;
        let hot = tokens().focus_stroke().color;

        let shapes = frame(&mut state);
        assert_eq!(strokes_in(&shapes, rest), 2, "find and annotation at rest");
        assert_eq!(strokes_in(&shapes, hot), 0);

        state.pinned_find = Some((1, 0));
        let shapes = frame(&mut state);
        assert_eq!(strokes_in(&shapes, rest), 2);
        assert_eq!(
            strokes_in(&shapes, hot),
            1,
            "only the pinned find is highlighted"
        );
    }

    #[test]
    fn clicking_a_find_row_pins_it_and_again_unpins() {
        use egui_kittest::kittest::Queryable;
        let mut harness = list_harness();
        harness.run();
        harness.get_by_label("Find #1").click();
        harness.run();
        assert_eq!(harness.state().pinned_find, Some((4, 0)));
        harness.get_by_label("Find #1").click();
        harness.run();
        assert_eq!(harness.state().pinned_find, None);
    }

    #[test]
    fn clicking_an_image_row_opens_the_zoom_view() {
        use egui_kittest::kittest::Queryable;
        let mut harness = list_harness();
        harness.run();
        harness.get_by_label("Capture").click();
        harness.run();
        assert!(harness.state().zoom.is_some());
    }

    #[test]
    fn only_the_latest_attempt_opens_by_default() {
        use egui_kittest::kittest::Queryable;
        let mut harness = list_harness();
        harness.run();
        assert!(harness.query_by_label("first try").is_none());
        assert!(harness.query_by_label("2 found").is_some());
    }

    #[test]
    fn section_paths_are_unique_and_flat() {
        let entries = vec![
            ActionLogEntry::Text("lead".into()),
            ActionLogEntry::Section("A/B".into()),
            ActionLogEntry::Section("A/B".into()),
        ];
        let visible: Vec<usize> = (0..entries.len()).collect();
        let chunks = section_chunks(&entries, &visible);
        assert_eq!(
            section_paths(&chunks),
            vec![
                Some("Start".to_owned()),
                Some("A∕B".to_owned()),
                Some("A∕B (2)".to_owned()),
            ]
        );
    }

    #[test]
    fn few_items_stay_at_max_card_width() {
        let (w, cols) = item_gallery_metrics(2, 640.0);
        assert!((w - CARD_MAX).abs() < 0.01);
        assert_eq!(cols, 2);
    }

    #[test]
    fn many_items_fill_row_and_wrap() {
        let avail = 640.0;
        let (w, cols) = item_gallery_metrics(20, avail);
        let max_cols = crate::pickers::grid_column_count_for_width(avail, CARD_MIN, CARD_GAP);
        assert_eq!(cols, max_cols);
        let expected = (avail - CARD_GAP * (cols as f32 - 1.0)) / cols as f32;
        assert!((w - expected.clamp(CARD_MIN, CARD_MAX)).abs() < 0.01);
    }

    #[test]
    fn wider_window_adds_columns() {
        let (_, narrow) = item_gallery_metrics(20, 420.0);
        let (_, wide) = item_gallery_metrics(20, 900.0);
        assert!(wide > narrow);
    }
}
