//! Settings → Permissions rows and the first-start permissions popup.
//!
//! The host builds [`PermRow`]s from its probe (desktop) or system queries
//! (Android) and acts on the button a row reports.

use egui::{Color32, Key, Modifiers, RichText};

/// Where one permission stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermStatus {
    Granted,
    Needed,
    Checking,
    NotRequired,
    Unavailable,
    /// The state could not be read.
    Unknown,
}

impl PermStatus {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Granted => "Granted",
            Self::Needed => "Needed",
            Self::Checking => "Checking…",
            Self::NotRequired => "Not required",
            Self::Unavailable => "Unavailable",
            Self::Unknown => "Unknown",
        }
    }

    fn color(self) -> Color32 {
        let t = crate::theme::tokens();
        match self {
            Self::Granted => t.success,
            Self::Needed => t.warning,
            Self::Checking => t.accent,
            Self::NotRequired => t.text_muted,
            Self::Unavailable | Self::Unknown => t.danger,
        }
    }

    fn glyph(self) -> &'static str {
        match self {
            Self::Granted => egui_phosphor::regular::CHECK_CIRCLE,
            Self::Needed => egui_phosphor::regular::WARNING,
            Self::Checking => egui_phosphor::regular::CLOCK,
            Self::NotRequired => egui_phosphor::regular::MINUS_CIRCLE,
            Self::Unavailable | Self::Unknown => egui_phosphor::regular::X_CIRCLE,
        }
    }
}

/// A row button; `action` is reported when it is clicked.
#[derive(Debug, Clone)]
pub struct PermButton<A> {
    pub label: &'static str,
    pub tip: &'static str,
    pub enabled: bool,
    pub action: A,
}

/// One permission card.
#[derive(Debug, Clone)]
pub struct PermRow<A> {
    pub title: &'static str,
    /// Hover text on the title.
    pub tip: String,
    pub summary: &'static str,
    pub status: PermStatus,
    /// Warning line under the summary.
    pub detail: Option<String>,
    pub setup_steps: Vec<String>,
    /// Shell command with a Copy button.
    pub copy_command: Option<String>,
    pub buttons: Vec<PermButton<A>>,
}

/// Everything the Settings → Permissions page shows; the host fills it from
/// its probe (desktop) or system queries (Android).
pub struct PermPanel<'a, A> {
    pub title: &'a str,
    /// One line under the title.
    pub blurb: &'a str,
    /// Spinner + "Checking…" beside the title.
    pub busy: bool,
    /// `Some(enabled)` shows Refresh.
    pub refresh: Option<bool>,
    /// Probe failure, shown above the rows.
    pub error: Option<&'a str>,
    /// While no rows exist yet: the loading line in their place.
    pub loading: Option<&'a str>,
    /// With no rows and nothing loading: `(title, body)` of an empty state
    /// whose call to action is Refresh.
    pub empty: Option<(&'a str, &'a str)>,
    pub rows: &'a [PermRow<A>],
}

/// What the user asked of a [`PermPanel`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermPanelAction<A> {
    Refresh,
    /// A row button's action.
    Row(A),
}

/// Paint the Settings → Permissions page. Returns the user's request.
pub fn paint_panel<A: Clone>(
    ui: &mut egui::Ui,
    panel: PermPanel<'_, A>,
) -> Option<PermPanelAction<A>> {
    let mut action = None;
    if paint_header(ui, panel.title, panel.blurb, panel.busy, panel.refresh) {
        action = Some(PermPanelAction::Refresh);
    }
    if let Some(err) = panel.error {
        crate::widgets::status_icon(ui, crate::widgets::Severity::Error, err);
    }
    if panel.rows.is_empty() {
        if let Some(loading) = panel.loading {
            crate::widgets::loading_line(ui, RichText::new(loading).weak());
        } else if let Some((title, body)) = panel.empty {
            let cta = crate::widgets::empty_state(
                ui,
                title,
                Some(body),
                Some(crate::widgets::EmptyCta::Refresh("Refresh")),
                None,
            );
            if cta == crate::widgets::EmptyStateAction::Primary {
                action = Some(PermPanelAction::Refresh);
            }
        }
        return action;
    }
    paint_rows(ui, panel.rows)
        .map(PermPanelAction::Row)
        .or(action)
}

/// Panel heading: accent title, optional busy spinner, optional Refresh
/// (`Some(enabled)`), and a one-line blurb. Returns whether Refresh was clicked.
fn paint_header(
    ui: &mut egui::Ui,
    title: &str,
    blurb: &str,
    busy: bool,
    refresh: Option<bool>,
) -> bool {
    let mut clicked = false;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(title)
                .strong()
                .color(crate::theme::tokens().accent),
        );
        if busy {
            crate::widgets::brand_spinner(ui);
            ui.weak("Checking…");
        }
        if let Some(enabled) = refresh {
            // The scroll clip is inset by the reserved scrollbar lane, but
            // max_rect is not — right_button_row clamps before right-aligning.
            crate::widgets::right_button_row(ui, |ui| {
                clicked = ui
                    .add_enabled(
                        enabled,
                        crate::widgets::Button::text("Refresh")
                            .tip(crate::help::chrome::PERM_REFRESH),
                    )
                    .clicked();
            });
        }
    });
    ui.label(crate::text::caption(blurb));
    clicked
}

/// Paint `rows` as cards. Returns the clicked button's action.
fn paint_rows<A: Clone>(ui: &mut egui::Ui, rows: &[PermRow<A>]) -> Option<A> {
    let mut clicked = None;
    for row in rows {
        if let Some(a) = paint_row(ui, row) {
            clicked = Some(a);
        }
    }
    clicked
}

fn paint_row<A: Clone>(ui: &mut egui::Ui, row: &PermRow<A>) -> Option<A> {
    let mut clicked = None;
    crate::theme::section_frame(ui).show(ui, |ui| {
        row_header(ui, row);
        ui.label(crate::text::caption(row.summary));
        if let Some(detail) = &row.detail {
            crate::widgets::status_icon(ui, crate::widgets::Severity::Warn, detail);
        }
        for step in &row.setup_steps {
            ui.label(RichText::new(format!("• {step}")).small());
        }
        if let Some(cmd) = &row.copy_command {
            copy_line(ui, cmd);
        }
        if !row.buttons.is_empty() {
            ui.horizontal(|ui| {
                for b in &row.buttons {
                    if ui
                        .add_enabled(b.enabled, crate::widgets::Button::text(b.label).tip(b.tip))
                        .clicked()
                    {
                        clicked = Some(b.action.clone());
                    }
                }
            });
        }
    });
    clicked
}

/// Row title (hover shows the tip) with the status icon right-aligned; the
/// status word rides in the icon's hover tooltip.
///
/// The title wraps in the space left of the status. A nested scroll here sat
/// inside the settings scroller and collapsed the line to a sliver.
fn row_header<A>(ui: &mut egui::Ui, row: &PermRow<A>) {
    let status = row.status;
    crate::widgets::fill_row(
        ui,
        |ui| {
            if status == PermStatus::Checking {
                crate::widgets::brand_spinner(ui).on_hover_text(status.label());
            } else {
                crate::widgets::controls::status_glyph(
                    ui,
                    status.glyph(),
                    status.color(),
                    status.label(),
                );
            }
        },
        |ui| {
            ui.add(egui::Label::new(RichText::new(row.title).strong()).wrap())
                .on_hover_text(&row.tip);
        },
    );
}

fn copy_line(ui: &mut egui::Ui, cmd: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.monospace(cmd);
        if ui.add(crate::widgets::Button::text("Copy")).clicked() {
            ui.ctx().copy_text(cmd.to_string());
        }
    });
}

/// One permission line in the first-start popup.
#[derive(Debug, Clone, Copy)]
pub struct IntroItem {
    pub title: &'static str,
    pub why: &'static str,
    /// Shell command the user must run themselves (Sqyre cannot grant it).
    pub copy_command: Option<&'static str>,
}

/// Popup id (also its area id).
pub(crate) const INTRO_ID: &str = "sqyre_permissions_intro";

/// First-start popup listing `items`. `waiting` swaps Continue for a spinner
/// while the host walks the OS prompts. Continue (or Enter) is the only way
/// out: Esc and backdrop clicks are ignored. Returns `true` when confirmed.
pub fn show_intro(
    ctx: &egui::Context,
    items: &[IntroItem],
    note: Option<&str>,
    waiting: bool,
) -> bool {
    let mut confirmed = false;
    crate::layout::show_modal_popup(ctx, egui::Id::new(INTRO_ID), |ui, layout| {
        ui.label(RichText::new("Before you start").strong().heading());
        ui.label(
            RichText::new(
                "Sqyre needs a few permissions to run macros. Nothing is asked until you click Continue.",
            )
            .weak(),
        );
        crate::layout::section_separator(ui);
        // Footer (Continue) stays outside the scroll. Reserve one interact
        // row plus egui `item_spacing`; the separator above owns no extra band.
        let footer_h = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
        let scroll_h =
            (layout.bounds.height() - layout.margin.y - ui.min_rect().height() - footer_h)
                .max(ui.spacing().interact_size.y);
        crate::layout::sqyre_scroll_area(
            crate::layout::ScrollAxis::Vertical,
            crate::layout::DragScroll::Never,
        )
        .id_salt("sqyre_permissions_intro_body")
        // Modal width is fixed; shrinking X would float the V-bar
        // off the frame edge. Y still hugs the content height.
        .auto_shrink([false, true])
        .max_height(scroll_h)
        .show(ui, |ui| {
            for item in items {
                ui.label(RichText::new(item.title).strong());
                ui.label(RichText::new(item.why).small());
                if let Some(cmd) = item.copy_command {
                    copy_line(ui, cmd);
                }
            }
            if let Some(note) = note {
                ui.label(crate::text::caption(note));
            }
            ui.label(
                RichText::new("You can review these any time in Settings → Permissions.")
                    .weak()
                    .small(),
            );
        });
        if waiting {
            ui.horizontal(|ui| {
                crate::widgets::brand_spinner(ui);
                ui.weak("Waiting for the system prompts…");
            });
        } else {
            let clicked = ui
                .add(crate::widgets::Button::confirm("Continue"))
                .clicked();
            let enter = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
            confirmed = clicked || enter;
        }
    });
    confirmed
}

#[cfg(test)]
mod tests {
    use super::*;

    const ITEMS: [IntroItem; 2] = [
        IntroItem {
            title: "Global hotkeys",
            why: "Sqyre listens for your macro hotkeys.",
            copy_command: None,
        },
        IntroItem {
            title: "Input devices",
            why: "Run this, then log out and back in:",
            copy_command: Some("sudo usermod -aG input $USER"),
        },
    ];

    fn intro_rect(size: egui::Vec2) -> (egui::Rect, egui::Rect) {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, size);
        // Areas settle their size over a couple of passes.
        for _ in 0..3 {
            let input = egui::RawInput {
                screen_rect: Some(screen),
                ..Default::default()
            };
            ctx.run_ui(input, |ui| {
                show_intro(ui.ctx(), &ITEMS, Some("note"), false);
            })
            .drop_without_applying_deltas();
        }
        let rect = ctx
            .memory(|m| m.area_rect(egui::Id::new(INTRO_ID)))
            .expect("intro area painted");
        (rect, crate::layout::dialog_constrain_rect(&ctx))
    }

    /// The body scroll caps at `scroll_h` ≈ the window, but must claim only
    /// what it paints — the pre-shrink `inner_rect` claim left the popup
    /// filling the whole window even with a short permission list.
    #[test]
    fn hugs_content_instead_of_filling_window() {
        let (rect, bounds) = intro_rect(egui::vec2(1200.0, 800.0));
        assert!(
            rect.height() < bounds.height() * 0.4,
            "intro {rect:?} must hug content, not fill {bounds:?}"
        );
    }

    #[test]
    fn fits_inside_narrow_window() {
        let (rect, bounds) = intro_rect(egui::vec2(320.0, 480.0));
        assert!(
            bounds.expand(0.5).contains_rect(rect),
            "intro {rect:?} must stay inside {bounds:?}"
        );
    }

    #[test]
    fn enter_confirms_the_intro() {
        let ctx = egui::Context::default();
        let mut input = egui::RawInput::default();
        input.events.push(egui::Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        let mut confirmed = false;
        ctx.run_ui(input, |ui| {
            confirmed = show_intro(ui.ctx(), &ITEMS, None, false);
        })
        .drop_without_applying_deltas();
        assert!(confirmed);
    }

    #[test]
    fn clicking_a_row_button_reports_its_action() {
        use egui_kittest::{kittest::Queryable, Harness};
        let rows = vec![PermRow {
            title: "Screen recording",
            tip: "tip".into(),
            summary: "summary",
            status: PermStatus::Needed,
            detail: None,
            setup_steps: Vec::new(),
            copy_command: None,
            buttons: vec![PermButton {
                label: "Share screen",
                tip: "share",
                enabled: true,
                action: 7_u8,
            }],
        }];
        let mut clicked = None;
        let mut harness = Harness::new_ui(|ui| {
            if let Some(a) = paint_rows(ui, &rows) {
                clicked = Some(a);
            }
        });
        harness.get_by_label("Share screen").click();
        harness.run();
        drop(harness);
        assert_eq!(clicked, Some(7));
    }
}
