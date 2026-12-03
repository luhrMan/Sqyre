//! Shared empty / filter-miss chrome for lists and panels.
//!
//! Layout: strong title, optional weak sentence, optional icon CTAs (tip-named).

use eframe::egui;

use super::{add_button, icon_button};

/// Which optional action button was clicked, if any.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EmptyStateAction {
    #[default]
    None,
    Primary,
    Secondary,
}

/// Icon chrome for an empty-state CTA — tip is the AccessKit / hover name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmptyCta {
    /// Green `+` ([`add_button`]).
    Add(&'static str),
    /// Import / download glyph.
    Import(&'static str),
    /// Refresh / arrows-clockwise glyph.
    ///
    /// Constructed from the native permissions panel (gated out of wasm builds).
    Refresh(&'static str),
}

/// Title + optional body for a list vacancy (zero rows or filter miss).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListVacancyCopy {
    pub title: String,
    pub body: &'static str,
}

/// Copy for an empty or filter-miss list body (`entity_plural` e.g. `"macros"`).
pub fn list_vacancy_copy(query: &str, entity_plural: &str) -> ListVacancyCopy {
    if query.trim().is_empty() {
        ListVacancyCopy {
            title: format!("No {entity_plural} yet"),
            body: "Nothing here yet — add one when you are ready.",
        }
    } else {
        ListVacancyCopy {
            title: format!("No matching {entity_plural}"),
            body: "Try a different search, or clear the filter.",
        }
    }
}

fn paint_empty_cta(ui: &mut egui::Ui, cta: EmptyCta) -> bool {
    match cta {
        EmptyCta::Add(tip) => add_button(ui, tip, true).clicked(),
        EmptyCta::Import(tip) => {
            icon_button(ui, egui_phosphor::regular::DOWNLOAD_SIMPLE, tip).clicked()
        }
        EmptyCta::Refresh(tip) => {
            icon_button(ui, egui_phosphor::regular::ARROW_CLOCKWISE, tip).clicked()
        }
    }
}

/// Paint a titled empty state: strong title, optional weak body, optional icon CTAs.
///
/// Primary is painted before secondary. Does not claim full available height
/// (avoids side-panel / dialog size ratchet).
pub fn empty_state(
    ui: &mut egui::Ui,
    title: &str,
    body: Option<&str>,
    primary: Option<EmptyCta>,
    secondary: Option<EmptyCta>,
) -> EmptyStateAction {
    // A single word wider than the pane (extreme user-dragged splits) wraps
    // mid-word ("collection/s yet"); truncating reads cleaner there.
    let font = egui::TextStyle::Body.resolve(ui.style());
    // Leave a small content-lane inset so wrapped prose cannot create a
    // subpixel horizontal overflow in a both-axis scroll host.
    let avail = (ui.available_width() - crate::theme::RECT_PAD).max(1.0);
    ui.set_max_width(avail);
    let splits_word = title.split_whitespace().any(|w| {
        ui.painter()
            .layout_no_wrap(w.to_owned(), font.clone(), egui::Color32::WHITE)
            .size()
            .x
            > avail
    });
    let title_label = egui::Label::new(egui::RichText::new(title).strong());
    if splits_word {
        ui.add(title_label.truncate());
    } else {
        ui.add(title_label);
    }
    if let Some(body) = body {
        // List hosts may use Extend for dense rows; vacancy prose still wraps
        // to the allocated pane instead of clipping at the right edge.
        ui.add(egui::Label::new(egui::RichText::new(body).weak()).wrap());
    }
    let mut clicked = EmptyStateAction::None;
    if primary.is_some() || secondary.is_some() {
        ui.horizontal(|ui| {
            if let Some(cta) = primary {
                if paint_empty_cta(ui, cta) {
                    clicked = EmptyStateAction::Primary;
                }
            }
            if let Some(cta) = secondary {
                if paint_empty_cta(ui, cta) {
                    clicked = EmptyStateAction::Secondary;
                }
            }
        });
    }
    clicked
}

/// Titled empty / no-match copy inside a filtered list body (no CTAs).
pub fn list_vacancy(ui: &mut egui::Ui, query: &str, visible: usize, entity_plural: &str) {
    if visible > 0 {
        return;
    }
    let copy = list_vacancy_copy(query, entity_plural);
    let _ = empty_state(ui, &copy.title, Some(copy.body), None, None);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_vacancy_copy_empty_vs_filter() {
        let empty = list_vacancy_copy("", "macros");
        assert_eq!(empty.title, "No macros yet");
        assert!(!empty.body.is_empty());

        let filtered = list_vacancy_copy("xyz", "programs");
        assert_eq!(filtered.title, "No matching programs");
        assert!(filtered.body.contains("clear the filter"));
    }

    #[test]
    fn list_vacancy_copy_trims_query() {
        let copy = list_vacancy_copy("   ", "items");
        assert_eq!(copy.title, "No items yet");
    }

    #[test]
    fn empty_state_action_default_is_none() {
        assert_eq!(EmptyStateAction::default(), EmptyStateAction::None);
    }

    #[test]
    fn empty_cta_variants_are_constructible() {
        let _ = [
            EmptyCta::Add("New"),
            EmptyCta::Import("Import"),
            EmptyCta::Refresh("Refresh"),
        ];
    }

    #[test]
    fn vacancy_body_wraps_inside_narrow_extend_host() {
        let ctx = egui::Context::default();
        let out = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(200.0, 200.0),
                )),
                ..Default::default()
            },
            |ui| {
                ui.allocate_ui_with_layout(
                    egui::vec2(100.0, 150.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
                        list_vacancy(ui, "", 0, "atlases");
                    },
                );
            },
        );
        let body = out.shapes.iter().find_map(|clipped| match &clipped.shape {
            egui::Shape::Text(text) if text.galley.text().contains("Nothing here") => Some(text),
            _ => None,
        });
        let body = body.expect("vacancy body painted");
        assert!(
            body.galley.size().x <= 100.0,
            "body exceeded its narrow host: {:?}",
            body.galley.size()
        );
        assert!(
            body.galley.rows.len() > 1,
            "body should wrap onto multiple rows: {:?}",
            body.galley.rows
        );
        out.drop_without_applying_deltas();
    }
}
