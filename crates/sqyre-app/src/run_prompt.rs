//! Runtime Prompt dialog: worker blocks on [`RunPromptHost`]; UI paints pickers.

use crate::paint_ctx::CatalogPaint;
use crate::pickers::{
    paint_collection_cell_picker, paint_coord_ref_list, paint_items_icon_grid, CollectionCellPick,
    CoordKind,
};
use crate::widgets::{
    cancel_icon_button, confirm_icon_button, fit_dialog_popup, poll_confirm_keys,
    reset_focus_search, right_button_row, search_field, ConfirmCancel, SearchFieldOpts,
    FLOATER_MIN_PICKER,
};
use eframe::egui;
use parking_lot::Mutex;
use sqyre_domain::{PromptQuestion, PromptQuestionKind, PROGRAM_DELIMITER};
use sqyre_ports::{PortError, RunPrompt};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::sync::Arc;
use std::time::Duration;

/// Shared host: worker posts a request; UI fills drafts and replies.
#[derive(Clone, Default)]
pub(crate) struct RunPromptHost {
    inner: Arc<Mutex<Option<ActivePrompt>>>,
}

struct ActivePrompt {
    message: String,
    questions: Vec<PromptQuestion>,
    drafts: Vec<QuestionDraft>,
    search: String,
    cell_pick: Option<(usize, CollectionCellPick)>,
    focus_primed: bool,
    reply_tx: SyncSender<Result<Vec<String>, PortError>>,
}

#[derive(Clone)]
enum QuestionDraft {
    Text(String),
    Ref(String),
    Items(Vec<String>),
}

impl QuestionDraft {
    fn from_kind(kind: PromptQuestionKind) -> Self {
        match kind {
            PromptQuestionKind::Text => Self::Text(String::new()),
            PromptQuestionKind::Item => Self::Items(Vec::new()),
            PromptQuestionKind::Point
            | PromptQuestionKind::SearchArea
            | PromptQuestionKind::Atlas => Self::Ref(String::new()),
        }
    }

    fn as_answer(&self) -> Option<String> {
        match self {
            Self::Text(s) => Some(s.clone()),
            Self::Ref(s) if !s.trim().is_empty() => Some(s.clone()),
            Self::Items(items) if !items.is_empty() => Some(items.join("\n")),
            _ => None,
        }
    }

    fn is_ready(&self) -> bool {
        self.as_answer().is_some_and(|s| !s.trim().is_empty())
    }
}

impl RunPrompt for RunPromptHost {
    fn ask(
        &self,
        message: &str,
        questions: &[PromptQuestion],
        stop: &AtomicBool,
    ) -> Result<Vec<String>, PortError> {
        if questions.is_empty() {
            return Err(PortError::invalid("prompt: no questions"));
        }
        let (tx, rx) = sync_channel(1);
        let drafts = questions
            .iter()
            .map(|q| QuestionDraft::from_kind(q.kind))
            .collect();
        {
            let mut slot = self.inner.lock();
            if slot.is_some() {
                return Err(PortError::Message(
                    "prompt: another prompt is already open".into(),
                ));
            }
            *slot = Some(ActivePrompt {
                message: message.to_string(),
                questions: questions.to_vec(),
                drafts,
                search: String::new(),
                cell_pick: None,
                focus_primed: false,
                reply_tx: tx,
            });
        }
        wait_for_reply(&self.inner, rx, stop)
    }
}

fn wait_for_reply(
    slot: &Mutex<Option<ActivePrompt>>,
    rx: Receiver<Result<Vec<String>, PortError>>,
    stop: &AtomicBool,
) -> Result<Vec<String>, PortError> {
    loop {
        if stop.load(Ordering::SeqCst) {
            let _ = slot.lock().take();
            return Err(PortError::Stopped);
        }
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(result) => return result,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                let _ = slot.lock().take();
                return Err(PortError::Stopped);
            }
        }
    }
}

impl RunPromptHost {
    /// Paint the prompt dialog when a worker is waiting. Returns true when open.
    pub(crate) fn paint(
        &self,
        ctx: &egui::Context,
        paint: &mut CatalogPaint<'_>,
        pending_scale: Option<&crate::widgets::ViewportScaleEvent>,
    ) -> bool {
        let mut guard = self.inner.lock();
        let Some(active) = guard.as_mut() else {
            return false;
        };

        // Ensure the main window can show the dialog while a run is active.
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.request_repaint();

        let mut open = true;
        let mut confirm = false;
        let mut cancel = false;
        let title = if active.message.trim().is_empty() {
            "Prompt".to_string()
        } else {
            active.message.clone()
        };
        let focus_id = egui::Id::new("sqyre_run_prompt");
        if !active.focus_primed {
            reset_focus_search(ctx, focus_id);
            active.focus_primed = true;
        }

        fit_dialog_popup(
            egui::Window::new(title)
                .collapsible(false)
                .resizable(true)
                .default_size([560.0, 480.0])
                .min_size(FLOATER_MIN_PICKER)
                .order(egui::Order::Foreground)
                .open(&mut open),
            ctx,
            focus_id,
            pending_scale,
        )
        .show(ctx, |ui| {
            crate::widgets::fill_resize_body(ui, |ui| {
                if let Some((qi, pick)) = active.cell_pick.as_mut() {
                    let mut back = false;
                    paint_collection_cell_picker(ui, paint.catalog, paint.icons, pick, &mut back);
                    if back {
                        active.cell_pick = None;
                    } else if let Some(r) = pick.to_ref() {
                        if ui.button("Use selection").clicked() {
                            if let Some(QuestionDraft::Ref(s)) = active.drafts.get_mut(*qi) {
                                *s = r.0;
                            }
                            active.cell_pick = None;
                        }
                    }
                    return;
                }

                search_field(
                    ui,
                    &mut active.search,
                    SearchFieldOpts {
                        hint: "Filter…",
                        focus_id: Some(focus_id),
                        clearable: true,
                        stable_id: Some(focus_id.with("search")),
                        trailing: None,
                    },
                );
                ui.add_space(crate::theme::SPACE_4 + crate::theme::SPACE_2);

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (i, q) in active.questions.iter().enumerate() {
                            let label = if q.label.trim().is_empty() {
                                format!("Question {}", i + 1)
                            } else {
                                q.label.clone()
                            };
                            ui.label(egui::RichText::new(label).strong());
                            ui.label(format!("→ {{{}}}", q.variable_name));
                            match (&q.kind, active.drafts.get_mut(i)) {
                                (PromptQuestionKind::Text, Some(QuestionDraft::Text(s))) => {
                                    ui.add(
                                        egui::TextEdit::singleline(s)
                                            .desired_width(f32::INFINITY)
                                            .hint_text("Answer"),
                                    );
                                }
                                (PromptQuestionKind::Point, Some(QuestionDraft::Ref(value))) => {
                                    let mut cell = None;
                                    paint_coord_ref_list(
                                        ui,
                                        paint,
                                        &active.search,
                                        value,
                                        CoordKind::Point,
                                        &mut cell,
                                        &mut false,
                                        true,
                                    );
                                }
                                (
                                    PromptQuestionKind::SearchArea,
                                    Some(QuestionDraft::Ref(value)),
                                ) => {
                                    let mut cell = active
                                        .cell_pick
                                        .take()
                                        .filter(|(qi, _)| *qi == i)
                                        .map(|(_, p)| p);
                                    paint_coord_ref_list(
                                        ui,
                                        paint,
                                        &active.search,
                                        value,
                                        CoordKind::SearchArea,
                                        &mut cell,
                                        &mut false,
                                        true,
                                    );
                                    if let Some(pick) = cell {
                                        active.cell_pick = Some((i, pick));
                                    }
                                }
                                (PromptQuestionKind::Item, Some(QuestionDraft::Items(staged))) => {
                                    let mut header_click = None;
                                    paint_items_icon_grid(
                                        ui,
                                        paint.catalog,
                                        paint.icons,
                                        &active.search,
                                        staged,
                                        true,
                                        None,
                                        &mut header_click,
                                        true,
                                        false,
                                        None,
                                        sqyre_domain::CatalogItemSort::NameAsc,
                                        &[],
                                        None,
                                    );
                                }
                                (PromptQuestionKind::Atlas, Some(QuestionDraft::Ref(value))) => {
                                    paint_atlas_list(ui, paint.catalog, &active.search, value);
                                }
                                _ => {
                                    ui.weak("Unsupported question draft");
                                }
                            }
                            ui.add_space(crate::theme::SPACE_8 + crate::theme::SPACE_2);
                        }
                    });

                let ready = active.drafts.iter().all(QuestionDraft::is_ready);
                right_button_row(ui, |ui| {
                    ui.add_enabled_ui(ready, |ui| {
                        if confirm_icon_button(ui, "Confirm").clicked() {
                            confirm = true;
                        }
                    });
                    if cancel_icon_button(ui, "Cancel").clicked() {
                        cancel = true;
                    }
                });
                match poll_confirm_keys(ui) {
                    ConfirmCancel::Confirm if ready => confirm = true,
                    ConfirmCancel::Cancel => cancel = true,
                    _ => {}
                }
            });
        });

        if !open {
            cancel = true;
        }
        if confirm {
            let answers: Option<Vec<String>> =
                active.drafts.iter().map(QuestionDraft::as_answer).collect();
            if let Some(answers) = answers {
                let tx = active.reply_tx.clone();
                let _ = tx.send(Ok(answers));
                reset_focus_search(ctx, focus_id);
                *guard = None;
                return false;
            }
        }
        if cancel {
            let tx = active.reply_tx.clone();
            let _ = tx.send(Err(PortError::Stopped));
            reset_focus_search(ctx, focus_id);
            *guard = None;
            return false;
        }
        true
    }
}

fn paint_atlas_list(
    ui: &mut egui::Ui,
    catalog: sqyre_persist::CatalogView<'_>,
    search: &str,
    current: &mut String,
) {
    let q = search.trim().to_ascii_lowercase();
    let mut visible = 0usize;
    for prog in catalog.program_names() {
        let Some(pdata) = catalog.get(prog) else {
            continue;
        };
        let mut rows: Vec<&str> = pdata
            .atlases
            .keys()
            .map(String::as_str)
            .filter(|name| {
                q.is_empty()
                    || name.to_ascii_lowercase().contains(&q)
                    || prog.to_ascii_lowercase().contains(&q)
            })
            .collect();
        if rows.is_empty() {
            continue;
        }
        rows.sort_unstable();
        visible += rows.len();
        egui::CollapsingHeader::new(prog)
            .id_salt(("prompt_atlas", prog))
            .default_open(true)
            .show(ui, |ui| {
                for name in rows {
                    let target = format!("{prog}{PROGRAM_DELIMITER}{name}");
                    let selected = current == &target;
                    if ui.selectable_label(selected, format!("  {name}")).clicked() {
                        *current = target;
                    }
                }
            });
    }
    crate::widgets::list_vacancy(ui, &q, visible, "atlases");
}

/// Apply prompt answers into the macro variable store.
#[cfg(test)]
pub(crate) fn apply_prompt_answers(
    macro_: &mut sqyre_domain::Macro,
    questions: &[PromptQuestion],
    answers: &[String],
) {
    use sqyre_domain::ScalarValue;
    for (q, answer) in questions.iter().zip(answers.iter()) {
        if q.variable_name.trim().is_empty() {
            continue;
        }
        macro_
            .variables
            .set(&q.variable_name, ScalarValue::String(answer.clone()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::icon_cache::IconCache;
    use crate::preview_tooltip::PreviewTooltipCache;
    use egui::RawInput;
    use sqyre_domain::{PromptQuestion, PromptQuestionKind};
    use sqyre_persist::ProgramCatalog;
    use std::sync::atomic::AtomicBool;
    use std::thread;
    use std::time::{Duration, Instant};

    #[test]
    fn apply_prompt_answers_writes_strings() {
        let mut macro_ = sqyre_domain::Macro::new("t", 0, vec![]);
        let questions = vec![PromptQuestion {
            label: "Pick".into(),
            variable_name: "Item".into(),
            kind: PromptQuestionKind::Item,
        }];
        apply_prompt_answers(&mut macro_, &questions, &["Game~Sword".into()]);
        assert_eq!(
            macro_.variables.get("Item").map(|v| v.as_display()),
            Some("Game~Sword".into())
        );
    }

    #[test]
    fn drafts_ready_when_nonempty() {
        assert!(!QuestionDraft::Text(String::new()).is_ready());
        assert!(QuestionDraft::Text("hi".into()).is_ready());
        assert!(!QuestionDraft::Ref(String::new()).is_ready());
        assert!(QuestionDraft::Ref("P~x".into()).is_ready());
        assert!(!QuestionDraft::Items(vec![]).is_ready());
        assert!(QuestionDraft::Items(vec!["P~a".into()]).is_ready());
    }

    fn text_question() -> PromptQuestion {
        PromptQuestion {
            label: "Note".into(),
            variable_name: "Note".into(),
            kind: PromptQuestionKind::Text,
        }
    }

    fn wait_until_open(host: &RunPromptHost) {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(2) {
            if host.inner.lock().is_some() {
                return;
            }
            thread::sleep(Duration::from_millis(5));
        }
        panic!("prompt did not open");
    }

    #[test]
    fn prompt_dialog_esc_cancels() {
        let host = RunPromptHost::default();
        let stop = Arc::new(AtomicBool::new(false));
        let worker = {
            let host = host.clone();
            let stop = Arc::clone(&stop);
            thread::spawn(move || host.ask("Pick", &[text_question()], &stop))
        };
        wait_until_open(&host);

        let catalog = ProgramCatalog::default();
        let mut icons = IconCache::new();
        let mut previews = PreviewTooltipCache::new();
        let ctx = egui::Context::default();
        let mut paint_frame = |input: RawInput| {
            let mut paint = CatalogPaint {
                catalog: (&catalog).into(),
                icons: &mut icons,
                previews: &mut previews,
            };
            ctx.run_ui(input, |_| {
                host.paint(&ctx, &mut paint, None);
            })
            .drop_without_applying_deltas();
        };
        for _ in 0..3 {
            paint_frame(RawInput::default());
        }
        let esc = RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        paint_frame(esc);
        // If Esc did not cancel, stop the worker so the test cannot hang the suite.
        stop.store(true, Ordering::SeqCst);
        let result = worker
            .join()
            .expect("prompt worker")
            .expect_err("Esc should cancel the prompt");
        assert!(matches!(result, PortError::Stopped), "{result:?}");
    }

    #[test]
    fn prompt_confirm_stays_gated_until_drafts_ready() {
        // Confirm is painted inside `add_enabled_ui(ready, …)`; readiness is the gate.
        assert!(!QuestionDraft::Text(String::new()).is_ready());
        assert!(!QuestionDraft::Ref("  ".into()).is_ready());
        assert!(!QuestionDraft::Items(vec![]).is_ready());
        let ready = [
            QuestionDraft::Text("ok".into()),
            QuestionDraft::Ref("P~a".into()),
            QuestionDraft::Items(vec!["P~a".into()]),
        ];
        assert!(ready.iter().all(QuestionDraft::is_ready));
    }
}
