//! Data Editor modal prompts: confirm, variant name, overlay icon picker, window picker.
//!
//! Draw methods return the user's decision; [`super::DataEditor`] applies it, so this
//! module never imports the editor and can be exercised with a bare `egui::Context`.

use crate::data_editor::preview::variant_display_label;
use crate::icons::cache::IconCache;
use crate::pickers::ActivePicker;
use egui;
use sqyre_persist::CatalogView;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PendingConfirm {
    Delete {
        label: String,
        /// What the delete also clears (macro fields, atlas members, overlay
        /// button refs, …), one line each; `None` until the editor fills it
        /// in from the catalog and macros.
        refs: Option<Vec<String>>,
    },
    /// Update renames onto a taken name.
    Replace(crate::layout::ReplaceConfirm),
    DeleteVariant {
        variant: String,
    },
    OverwriteVariant {
        variant: String,
        source: PathBuf,
    },
    /// Remove the mask PNG for the selected mask entity (shape settings stay).
    DeleteMaskImage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum VariantPrompt {
    /// Ask for a name before adding a non-first variant.
    Name { source: PathBuf },
    /// Ask for the new name of variant `from`.
    Rename { from: String },
}

/// What the variant-name prompt was answered with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum VariantNamed {
    Add { name: String, source: PathBuf },
    Rename { from: String, to: String },
}

/// Selection the confirm body describes (program icon, mask entity name).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct ConfirmSubject<'a> {
    pub program: Option<&'a str>,
    pub entity: Option<&'a str>,
}

/// Modal prompt state owned by the Data Editor.
#[derive(Debug, Default)]
pub(crate) struct EditorPrompts {
    pub confirm: crate::layout::ConfirmState<PendingConfirm>,
    pub(crate) variant_prompt: Option<VariantPrompt>,
    pub(crate) variant_name_draft: String,
    /// Overlay button id whose icon picker popup is open.
    pub(crate) overlay_icon_picker_for: Option<String>,
    /// Filter text for the overlay icon picker.
    pub(crate) overlay_icon_search: String,
    /// Running-window / coordinate / items picker for the active form.
    pub(crate) window_picker: ActivePicker,
}

impl EditorPrompts {
    /// Any prompt that owns keyboard input (Enter / Delete) over the editor body.
    pub(crate) fn any_open(&self) -> bool {
        self.confirm.is_open()
            || self.variant_prompt.is_some()
            || self.window_picker.is_open()
            || self.overlay_icon_picker_for.is_some()
    }

    /// Close prompts tied to the current entity selection.
    pub(crate) fn clear_entity_prompts(&mut self) {
        self.variant_prompt = None;
        self.overlay_icon_picker_for = None;
    }

    pub(crate) fn ask_variant_name(&mut self, source: PathBuf) {
        self.variant_name_draft.clear();
        self.variant_prompt = Some(VariantPrompt::Name { source });
    }

    /// Ask for a new name for variant `from`, starting from its name.
    pub(crate) fn ask_variant_rename(&mut self, from: String) {
        self.variant_name_draft.clone_from(&from);
        self.variant_prompt = Some(VariantPrompt::Rename { from });
    }

    pub(crate) fn open_overlay_icon_picker(&mut self, button_id: String) {
        self.overlay_icon_search.clear();
        self.overlay_icon_picker_for = Some(button_id);
    }

    /// Draw the pending confirm; returns it with the chosen answer's index
    /// once the user answers.
    pub(crate) fn draw_confirm(
        &mut self,
        ctx: &egui::Context,
        catalog: CatalogView<'_>,
        icons: &mut IconCache,
        subject: ConfirmSubject<'_>,
    ) -> Option<(PendingConfirm, usize)> {
        let answer = self.confirm.show(
            ctx,
            |confirm| {
                let (title, verb) = match confirm {
                    PendingConfirm::Delete { .. } | PendingConfirm::DeleteVariant { .. } => {
                        ("Delete", "Delete")
                    }
                    PendingConfirm::DeleteMaskImage => ("Remove Image", "Remove"),
                    PendingConfirm::Replace(_) => {
                        return ("Overwrite", crate::layout::REPLACE_ANSWERS);
                    }
                    PendingConfirm::OverwriteVariant { .. } => ("Overwrite", "Overwrite"),
                };
                (title, crate::layout::Answers::Verb(verb))
            },
            |ui, confirm| paint_confirm_body(ui, confirm, catalog, icons, subject),
        );
        match answer {
            Some((confirm, crate::widgets::ConfirmChoice::Choice(i))) => Some((confirm, i)),
            _ => None,
        }
    }

    /// Draw the variant-name prompt; returns its answer on submit.
    pub(crate) fn draw_variant_name_prompt(&mut self, ctx: &egui::Context) -> Option<VariantNamed> {
        let prompt = self.variant_prompt.clone()?;
        let (title, label, verb) = match &prompt {
            VariantPrompt::Name { .. } => ("Add Icon Variant", "New icon variant name", "Add"),
            VariantPrompt::Rename { .. } => ("Rename Icon Variant", "New name", "Rename"),
        };
        let mut submit = false;
        let mut cancel = false;
        crate::layout::show_prompt(ctx, crate::layout::prompt_id(title), |ui, _| {
            ui.label(label);
            let name_w = crate::widgets::name_edit_width(ui, &self.variant_name_draft, "");
            ui.add(
                crate::widgets::TextEdit::singleline(&mut self.variant_name_draft)
                    .width(crate::widgets::TextWidth::Fixed(name_w)),
            );
            match crate::widgets::confirm_cancel_row(ui, verb, true) {
                crate::widgets::ConfirmCancel::Cancel => cancel = true,
                crate::widgets::ConfirmCancel::Confirm => submit = true,
                crate::widgets::ConfirmCancel::None => {}
            }
        });
        if cancel || submit {
            let name = self.variant_name_draft.trim().to_string();
            self.variant_prompt = None;
            self.variant_name_draft.clear();
            return submit.then_some(match prompt {
                VariantPrompt::Name { source } => VariantNamed::Add { name, source },
                VariantPrompt::Rename { from } => VariantNamed::Rename { from, to: name },
            });
        }
        None
    }
}

/// The question a pending confirm asks.
fn paint_confirm_body(
    ui: &mut egui::Ui,
    confirm: &PendingConfirm,
    catalog: CatalogView<'_>,
    icons: &mut IconCache,
    subject: ConfirmSubject<'_>,
) {
    match confirm {
        PendingConfirm::Delete { label, refs } => {
            ui.horizontal(|ui| {
                if let Some(prog) = subject.program {
                    crate::icons::cache::paint_program_icon(ui, catalog, icons, prog);
                }
                ui.label(format!("Delete {label}? This cannot be undone."));
            });
            crate::layout::paint_ref_lines(ui, refs.as_deref().unwrap_or_default());
        }
        PendingConfirm::Replace(replace) => replace.paint(ui),
        PendingConfirm::DeleteVariant { variant } => {
            ui.label(format!(
                "Delete icon variant “{}”? This cannot be undone.",
                variant_display_label(variant)
            ));
        }
        PendingConfirm::OverwriteVariant { variant, .. } => {
            ui.label(format!(
                "Variant “{}” already exists. Overwrite it?",
                variant_display_label(variant)
            ));
        }
        PendingConfirm::DeleteMaskImage => {
            let name = subject.entity.unwrap_or_default();
            ui.label(format!(
                "Remove the mask image for “{name}”? Searches fall back to the shape settings. This cannot be undone."
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::test_util::key_down;

    #[test]
    fn any_open_tracks_each_prompt() {
        let mut p = EditorPrompts::default();
        assert!(!p.any_open());
        p.confirm.open(PendingConfirm::DeleteMaskImage);
        assert!(p.any_open());
        p.confirm.close();
        p.ask_variant_name(PathBuf::from("a.png"));
        assert!(p.any_open());
        p.clear_entity_prompts();
        assert!(!p.any_open());
        p.open_overlay_icon_picker("btn".into());
        assert!(p.any_open());
        p.clear_entity_prompts();
        assert!(!p.any_open());
    }

    #[test]
    fn ask_variant_name_resets_draft() {
        let mut p = EditorPrompts {
            variant_name_draft: "stale".into(),
            ..Default::default()
        };
        p.ask_variant_name(PathBuf::from("b.png"));
        assert!(p.variant_name_draft.is_empty());
        assert_eq!(
            p.variant_prompt,
            Some(VariantPrompt::Name {
                source: PathBuf::from("b.png")
            })
        );
    }

    #[test]
    fn open_overlay_icon_picker_resets_search() {
        let mut p = EditorPrompts {
            overlay_icon_search: "old".into(),
            ..Default::default()
        };
        p.open_overlay_icon_picker("btn".into());
        assert!(p.overlay_icon_search.is_empty());
        assert_eq!(p.overlay_icon_picker_for.as_deref(), Some("btn"));
    }

    #[test]
    fn draw_confirm_paints_without_data_editor() {
        let cat = sqyre_persist::ProgramCatalog::default();
        let mut icons = IconCache::default();
        let mut prompts = EditorPrompts::default();
        prompts.confirm.open(PendingConfirm::Delete {
            label: "program “Game”".into(),
            refs: Some(vec!["macro “Farm” — Move point".into()]),
        });
        let ctx = egui::Context::default();
        let screen = crate::widgets::test_util::screen(800.0, 600.0);
        // First frames are egui's invisible sizing pass.
        for frame in 0..4 {
            crate::widgets::test_util::paint(
                &ctx,
                egui::RawInput {
                    time: Some(frame as f64 * 0.05),
                    predicted_dt: 0.05,
                    ..crate::widgets::test_util::input(screen)
                },
                |ui| {
                    let confirmed = prompts.draw_confirm(
                        ui.ctx(),
                        CatalogView::from(&cat),
                        &mut icons,
                        ConfirmSubject::default(),
                    );
                    assert!(confirmed.is_none(), "no click yet");
                },
            );
        }
        assert!(
            prompts.confirm.is_open(),
            "confirm stays open until the user chooses"
        );
        assert!(prompts.any_open(), "confirm owns keyboard while open");
        let rect = ctx.memory(|m| m.area_rect(crate::layout::prompt_id("Delete")));
        assert!(
            rect.is_some_and(|r| r.width() > 1.0 && r.height() > 1.0),
            "confirm window area should exist after settling"
        );
    }

    #[test]
    fn draw_confirm_escape_dismisses() {
        let cat = sqyre_persist::ProgramCatalog::default();
        let mut icons = IconCache::default();
        let mut prompts = EditorPrompts::default();
        prompts
            .confirm
            .open(PendingConfirm::Replace(crate::layout::ReplaceConfirm::new(
                &sqyre_persist::Library::default(),
                sqyre_domain::EntityTarget::of(
                    sqyre_domain::ProgramEntityKind::Item,
                    "Game",
                    "Elixir",
                ),
                "Potion".into(),
                &[],
            )));
        let ctx = egui::Context::default();
        let screen = crate::widgets::test_util::screen(800.0, 600.0);
        // egui's first frames are an invisible sizing pass.
        for frame in 0..3 {
            crate::widgets::test_util::paint(
                &ctx,
                egui::RawInput {
                    time: Some(frame as f64 * 0.05),
                    predicted_dt: 0.05,
                    ..crate::widgets::test_util::input(screen)
                },
                |ui| {
                    let _ = prompts.draw_confirm(
                        ui.ctx(),
                        CatalogView::from(&cat),
                        &mut icons,
                        ConfirmSubject::default(),
                    );
                },
            );
        }
        assert!(prompts.confirm.is_open(), "still open after sizing");
        let mut esc = egui::RawInput {
            time: Some(0.2),
            predicted_dt: 0.05,
            ..crate::widgets::test_util::input(screen)
        };
        esc.events.push(key_down(egui::Key::Escape));
        crate::widgets::test_util::paint(&ctx, esc, |ui| {
            let _ = prompts.draw_confirm(
                ui.ctx(),
                CatalogView::from(&cat),
                &mut icons,
                ConfirmSubject::default(),
            );
        });
        assert!(
            !prompts.confirm.is_open(),
            "Esc should clear the pending confirm via confirm_cancel_row"
        );
        assert!(!prompts.any_open());
    }

    #[test]
    fn draw_confirm_enter_confirms_overwrite() {
        let cat = sqyre_persist::ProgramCatalog::default();
        let mut icons = IconCache::default();
        let pending = PendingConfirm::Replace(crate::layout::ReplaceConfirm::new(
            &sqyre_persist::Library::default(),
            sqyre_domain::EntityTarget::of(sqyre_domain::ProgramEntityKind::Item, "Game", "Elixir"),
            "Potion".into(),
            &[],
        ));
        let mut prompts = EditorPrompts::default();
        prompts.confirm.open(pending.clone());
        let ctx = egui::Context::default();
        let screen = crate::widgets::test_util::screen(800.0, 600.0);
        for frame in 0..3 {
            crate::widgets::test_util::paint(
                &ctx,
                egui::RawInput {
                    time: Some(frame as f64 * 0.05),
                    predicted_dt: 0.05,
                    ..crate::widgets::test_util::input(screen)
                },
                |ui| {
                    let confirmed = prompts.draw_confirm(
                        ui.ctx(),
                        CatalogView::from(&cat),
                        &mut icons,
                        ConfirmSubject::default(),
                    );
                    assert!(confirmed.is_none(), "no Enter yet");
                },
            );
        }
        assert!(prompts.confirm.is_open(), "still open after sizing");
        let rect = ctx.memory(|m| m.area_rect(crate::layout::prompt_id("Overwrite")));
        assert!(
            rect.is_some_and(|r| r.width() > 1.0 && r.height() > 1.0),
            "overwrite confirm should use the Overwrite title"
        );

        let mut enter = egui::RawInput {
            time: Some(0.2),
            predicted_dt: 0.05,
            ..crate::widgets::test_util::input(screen)
        };
        enter.events.push(key_down(egui::Key::Enter));
        let mut confirmed = None;
        let out = crate::widgets::test_util::paint(&ctx, enter, |ui| {
            confirmed = prompts.draw_confirm(
                ui.ctx(),
                CatalogView::from(&cat),
                &mut icons,
                ConfirmSubject::default(),
            );
        });
        let painted_verb = out.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => text.galley.text().contains("Overwrite"),
            _ => false,
        });
        assert!(
            painted_verb,
            "overwrite confirm should paint the Overwrite verb"
        );
        let painted_clear = out.iter().any(|clipped| match &clipped.shape {
            egui::Shape::Text(text) => text.galley.text() == "Clear",
            _ => false,
        });
        assert!(painted_clear, "the replace confirm offers Clear");
        assert_eq!(confirmed, Some((pending, 0)), "Enter chooses Overwrite");
        assert!(
            !prompts.confirm.is_open(),
            "Enter should clear the pending overwrite"
        );
        assert!(!prompts.any_open());
    }
}
