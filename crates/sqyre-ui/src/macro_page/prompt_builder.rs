//! Local AI Macro Builder: NL editor with `@` autocomplete, prompt copy, YAML import.

use crate::editor_programs::is_editor_listed_program;
use crate::help::chrome as ht;
use crate::model::{program_entities, CatalogEntityKind};
use crate::widgets::autocomplete::{
    show_token_autocomplete, token_autocomplete_keys, OpenToken, TokenEditor, TokenRow,
};
use crate::widgets::status_banner::StatusBanner;
use egui;
use sqyre_domain::{action_type_table, Macro, PROGRAM_DELIMITER};
use sqyre_persist::CatalogView;

const WINDOW_ID: &str = "sqyre_macro_prompt_builder";
const AC_LIMIT: usize = 16;
const NL_ROWS: usize = 6;
const PROMPT_ROWS: usize = 10;
const YAML_ROWS: usize = 8;

/// Outcome from one frame of the builder window.
#[derive(Debug, Default)]
pub enum PromptBuilderOutcome {
    #[default]
    None,
    /// Decoded + validated macro ready for transactional insert.
    ImportMacro(Box<Macro>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SuggestionKind {
    Action,
    Macro,
    Entity,
    KindPrefix,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Suggestion {
    pub kind: SuggestionKind,
    pub label: String,
    pub insert: String,
    pub hint: String,
}

#[derive(Debug, Default)]
pub struct MacroPromptBuilderUi {
    pub open: bool,
    nl_draft: String,
    generated_prompt: String,
    import_yaml: String,
    pub status: StatusBanner,
}

impl MacroPromptBuilderUi {
    pub fn is_open(&self) -> bool {
        self.open
    }

    pub fn open_builder(&mut self) {
        self.open = true;
        self.status.clear();
    }

    /// Paint the builder. Returns a macro ready to import when the user confirms.
    /// Middle-pane host (Main central when builder open).
    pub fn show_in_pane(
        &mut self,
        ui: &mut egui::Ui,
        macros: &[Macro],
        catalog: CatalogView<'_>,
    ) -> PromptBuilderOutcome {
        if !self.open {
            return PromptBuilderOutcome::None;
        }
        let suggestions = collect_suggestions(macros, catalog);
        let mut outcome = PromptBuilderOutcome::None;
        // Esc after fill body so an open `@` autocomplete consumes Esc first.
        if crate::widgets::consume_escape(ui) {
            self.open = false;
            return PromptBuilderOutcome::None;
        }
        self.body(ui, macros, catalog, &suggestions, &mut outcome);
        outcome
    }

    fn body(
        &mut self,
        ui: &mut egui::Ui,
        macros: &[Macro],
        catalog: CatalogView<'_>,
        suggestions: &[Suggestion],
        outcome: &mut PromptBuilderOutcome,
    ) {
        // One bounded scroll for the whole body: a multiline TextEdit claims
        // `desired_rows * line_height` (plus its hint galley) regardless of any
        // viewport cap, so capped per-editor scrolls pushed editor rects under
        // the button rows. Inside a single scroll every widget is sequential —
        // nothing can overlap, and short windows scroll instead of clipping.
        let w = crate::layout::visible_width(ui);
        let h = ui.available_height();
        crate::layout::show_dialog_scroll_mod(
            ui,
            w,
            h,
            |s| s.id_salt("prompt_body"),
            |ui| {
                self.body_inner(ui, macros, catalog, suggestions, outcome);
            },
        );
    }

    fn body_inner(
        &mut self,
        ui: &mut egui::Ui,
        macros: &[Macro],
        catalog: CatalogView<'_>,
        suggestions: &[Suggestion],
        outcome: &mut PromptBuilderOutcome,
    ) {
        ui.label(
            egui::RichText::new("Describe the macro")
                .strong()
                .size(ui.style().text_styles[&egui::TextStyle::Heading].size * 0.85),
        );
        ui.small("Type @ for actions, macros, and catalog entities (Program~Name).");
        at_ref_text_edit(
            ui,
            egui::Id::new(WINDOW_ID).with("nl"),
            &mut self.nl_draft,
            suggestions,
            NL_ROWS,
        );

        crate::layout::show_overflow(ui, "prompt_generate", 1.0, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !self.nl_draft.trim().is_empty(),
                        crate::widgets::Button::icon(
                            egui_phosphor::regular::SPARKLE,
                            ht::PROMPT_GENERATE,
                        ),
                    )
                    .clicked()
                {
                    self.generated_prompt = build_prompt(&self.nl_draft, macros, catalog);
                    self.status
                        .set_ok("Prompt generated — copy and paste into any AI tool.");
                }
                if ui
                    .add_enabled(
                        !self.generated_prompt.is_empty(),
                        crate::widgets::Button::icon(egui_phosphor::regular::COPY, ht::PROMPT_COPY),
                    )
                    .clicked()
                {
                    ui.ctx().copy_text(self.generated_prompt.clone());
                    self.status.set_ok("Prompt copied to clipboard.");
                }
            });
        });

        crate::layout::section_separator(ui);
        ui.strong("Generated prompt");
        let mut prompt = self.generated_prompt.clone();
        ui.add(
            crate::widgets::TextEdit::multiline(&mut prompt)
                .id(egui::Id::new(WINDOW_ID).with("prompt"))
                .width(crate::widgets::TextWidth::Fixed(f32::INFINITY))
                .rows(PROMPT_ROWS)
                .read_only()
                .font(egui::TextStyle::Monospace),
        );

        crate::layout::section_separator(ui);
        ui.strong("Import AI response");
        ui.small("Paste the YAML macro returned by the AI (no markdown fences).");
        ui.add(
            crate::widgets::TextEdit::multiline(&mut self.import_yaml)
                .id(egui::Id::new(WINDOW_ID).with("yaml"))
                .width(crate::widgets::TextWidth::Fixed(f32::INFINITY))
                .rows(YAML_ROWS)
                .hint("name: …\nroot:\n type: loop\n …")
                .font(egui::TextStyle::Monospace),
        );

        crate::layout::show_overflow(ui, "prompt_import", 1.0, |ui| {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !self.import_yaml.trim().is_empty(),
                        crate::widgets::Button::icon(
                            egui_phosphor::regular::LIST_CHECKS,
                            ht::PROMPT_VALIDATE,
                        ),
                    )
                    .clicked()
                {
                    match sqyre_validate::prepare_import_macro_yaml(&self.import_yaml, &[]) {
                        Ok(m) => self
                            .status
                            .set_ok(format!("Valid macro \"{}\" — ready to import.", m.name)),
                        Err(e) => self.status.set_err(e.to_string()),
                    }
                }
                let existing: Vec<String> = macros.iter().map(|m| m.name.clone()).collect();
                if ui
                    .add_enabled(
                        !self.import_yaml.trim().is_empty(),
                        crate::widgets::Button::icon(
                            egui_phosphor::regular::PLUS,
                            ht::PROMPT_IMPORT,
                        )
                        .tone(crate::widgets::ButtonTone::Start),
                    )
                    .clicked()
                {
                    match sqyre_validate::prepare_import_macro_yaml(&self.import_yaml, &existing) {
                        Ok(m) => {
                            self.status.set_ok(format!("Importing \"{}\"…", m.name));
                            self.import_yaml.clear();
                            *outcome = PromptBuilderOutcome::ImportMacro(Box::new(m));
                        }
                        Err(e) => self.status.set_err(e.to_string()),
                    }
                }
            });
        });

        self.status.paint(ui);
    }
}

// ── Autocomplete ────────────────────────────────────────────────────────────

fn at_ref_text_edit(
    ui: &mut egui::Ui,
    id: egui::Id,
    value: &mut String,
    suggestions: &[Suggestion],
    rows: usize,
) {
    let ac_id = id.with("at_ac");
    let keys = token_autocomplete_keys(ui, ac_id);

    let output = crate::widgets::TextEdit::multiline(value)
        .id(id)
        .width(crate::widgets::TextWidth::Fixed(f32::INFINITY))
        .rows(rows)
        .hint(
            "e.g. Click @entity:General~Monitor 1 Center when @action:imagesearch finds the button",
        )
        .show(ui);

    let cursor_char = output.cursor_range.map(|r| r.primary.index.0);
    let token = cursor_char.and_then(|c| find_incomplete_at_token(value, c));
    let rows: Vec<TokenRow> = token
        .as_ref()
        .map(|t| filter_suggestions(suggestions, &t.query, AC_LIMIT))
        .unwrap_or_default()
        .into_iter()
        .map(|sug| TokenRow {
            text: format!("{}  —  {}", sug.insert, sug.hint),
            insert: sug.insert,
        })
        .collect();
    let editor = TokenEditor {
        edit_id: id,
        ac_id,
        response: &output.response,
        min_width: 220.0,
    };
    show_token_autocomplete(ui, &editor, value, cursor_char, token.as_ref(), &rows, keys);
}

/// Find an open `@…` span ending at `cursor_char`.
pub(crate) fn find_incomplete_at_token(text: &str, cursor_char: usize) -> Option<OpenToken> {
    let before: String = text.chars().take(cursor_char).collect();
    let start_byte = before.rfind('@')?;
    // Abort if `@` is mid-word (e.g. email).
    if start_byte > 0 {
        let prev = before[..start_byte].chars().next_back()?;
        if prev.is_alphanumeric() || prev == '_' {
            return None;
        }
    }
    let after = &before[start_byte + 1..];
    if after.contains('\n') {
        return None;
    }
    let start_char = before[..start_byte].chars().count();
    Some(OpenToken {
        start_char,
        query: after.to_string(),
    })
}

pub(crate) fn collect_suggestions(macros: &[Macro], catalog: CatalogView<'_>) -> Vec<Suggestion> {
    let mut out = Vec::new();
    out.push(Suggestion {
        kind: SuggestionKind::KindPrefix,
        label: "action".into(),
        insert: "@action:".into(),
        hint: "Action type".into(),
    });
    out.push(Suggestion {
        kind: SuggestionKind::KindPrefix,
        label: "macro".into(),
        insert: "@macro:".into(),
        hint: "Existing macro".into(),
    });
    out.push(Suggestion {
        kind: SuggestionKind::KindPrefix,
        label: "entity".into(),
        insert: "@entity:".into(),
        hint: "Catalog entity".into(),
    });

    for meta in action_type_table() {
        out.push(Suggestion {
            kind: SuggestionKind::Action,
            label: meta.label.to_string(),
            insert: format!("@action:{}", meta.action_type.key()),
            hint: meta.description.to_string(),
        });
    }

    for m in macros {
        out.push(Suggestion {
            kind: SuggestionKind::Macro,
            label: m.name.clone(),
            insert: format!("@macro:{}", m.name),
            hint: "Macro".into(),
        });
    }

    push_catalog_suggestions(&mut out, catalog);
    out
}

fn push_catalog_suggestions(out: &mut Vec<Suggestion>, catalog: CatalogView<'_>) {
    let res = catalog.resolution_key();
    for program in catalog.program_names() {
        if !is_editor_listed_program(program) {
            continue;
        }
        out.push(Suggestion {
            kind: SuggestionKind::Entity,
            label: program.clone(),
            insert: format!("@entity:{program}"),
            hint: "Program".into(),
        });
        let Some(prog) = catalog.get(program) else {
            continue;
        };
        for kind in CatalogEntityKind::ALL {
            for e in program_entities(prog, res, kind) {
                out.push(Suggestion {
                    kind: SuggestionKind::Entity,
                    label: e.label.to_string(),
                    insert: format!("@entity:{program}{PROGRAM_DELIMITER}{}", e.label),
                    hint: format!("{} · {program}", kind.label()),
                });
            }
        }
    }
}

pub(crate) fn filter_suggestions(all: &[Suggestion], query: &str, limit: usize) -> Vec<Suggestion> {
    let q = query.to_ascii_lowercase();
    let (kind_filter, needle) = parse_query_filter(&q);

    let mut out: Vec<Suggestion> = all
        .iter()
        .filter(|s| match kind_filter {
            Some("action") => {
                s.kind == SuggestionKind::Action
                    || (s.kind == SuggestionKind::KindPrefix && s.label == "action")
            }
            Some("macro") => {
                s.kind == SuggestionKind::Macro
                    || (s.kind == SuggestionKind::KindPrefix && s.label == "macro")
            }
            Some("entity") => {
                s.kind == SuggestionKind::Entity
                    || (s.kind == SuggestionKind::KindPrefix && s.label == "entity")
            }
            Some(_) | None => true,
        })
        .filter(|s| {
            if needle.is_empty() {
                // With a kind selected, skip the kind-prefix row itself.
                if kind_filter.is_some() {
                    return s.kind != SuggestionKind::KindPrefix;
                }
                return true;
            }
            let insert_l = s.insert.to_ascii_lowercase();
            let label_l = s.label.to_ascii_lowercase();
            let hint_l = s.hint.to_ascii_lowercase();
            // Match against insert without the @kind: prefix for convenience.
            let bare = insert_l
                .strip_prefix("@action:")
                .or_else(|| insert_l.strip_prefix("@macro:"))
                .or_else(|| insert_l.strip_prefix("@entity:"))
                .unwrap_or(insert_l.as_str());
            bare.contains(needle)
                || label_l.contains(needle)
                || hint_l.contains(needle)
                || insert_l.contains(needle)
        })
        .cloned()
        .collect();

    // Prefer kind prefixes when the query is still a partial kind name.
    if kind_filter.is_none() && !needle.is_empty() {
        out.sort_by_key(|s| {
            let prefix_boost = if s.kind == SuggestionKind::KindPrefix {
                0u8
            } else {
                1
            };
            (prefix_boost, s.insert.clone())
        });
    }

    out.truncate(limit);
    out
}

fn parse_query_filter(q: &str) -> (Option<&str>, &str) {
    if let Some(rest) = q.strip_prefix("action:") {
        (Some("action"), rest)
    } else if let Some(rest) = q.strip_prefix("macro:") {
        (Some("macro"), rest)
    } else if let Some(rest) = q.strip_prefix("entity:") {
        (Some("entity"), rest)
    } else {
        (None, q)
    }
}

// ── Prompt generation ───────────────────────────────────────────────────────

/// Build a schema- and catalog-aware prompt for an external AI tool.
pub(crate) fn build_prompt(user_nl: &str, macros: &[Macro], catalog: CatalogView<'_>) -> String {
    let mut out = String::with_capacity(4096);
    out.push_str(SYSTEM_PROMPT_HEADER);
    out.push_str("\n\n## Allowed action types\n");
    for meta in action_type_table() {
        out.push_str(&format!(
            "- `{}` ({}) — {}\n",
            meta.action_type.key(),
            meta.label,
            meta.description
        ));
    }

    out.push_str("\n## Existing macros (do not redefine; reference with @macro:Name / runmacro)\n");
    if macros.is_empty() {
        out.push_str(sqyre_domain::EMPTY_NONE);
        out.push('\n');
    } else {
        for m in macros {
            out.push_str(&format!("- {}\n", m.name));
        }
    }

    out.push_str("\n## Catalog entities (prefer these refs: Program~Entity)\n");
    append_catalog_inventory(&mut out, catalog);

    out.push_str("\n## User request\n");
    out.push_str(user_nl.trim());
    out.push('\n');

    out.push_str(SYSTEM_PROMPT_FOOTER);
    out
}

fn append_catalog_inventory(out: &mut String, catalog: CatalogView<'_>) {
    let res = catalog.resolution_key();
    let mut any = false;
    for program in catalog.program_names() {
        if !is_editor_listed_program(program) {
            continue;
        }
        any = true;
        out.push_str(&format!("### {program}\n"));
        let Some(prog) = catalog.get(program) else {
            continue;
        };
        for kind in CatalogEntityKind::ALL {
            let entities = program_entities(prog, res, kind);
            if entities.is_empty() {
                continue;
            }
            let refs: Vec<String> = entities
                .iter()
                .map(|e| format!("{program}{PROGRAM_DELIMITER}{}", e.label))
                .collect();
            out.push_str(&format!("{}: {}\n", kind.plural(), refs.join(", ")));
        }
    }
    if !any {
        out.push_str("(empty catalog — use General seed entities when available)\n");
    }
}

const SYSTEM_PROMPT_HEADER: &str = r#"You are a Sqyre macro author. Output ONLY valid Sqyre macro YAML for one macro
(the value stored under macros.<name>, including the `name` field). No markdown
fences, no commentary, no surrounding db.yaml wrapper.

HARD RULES
1. Root MUST be: { type: loop, name: root, count: 1, subactions: [...] }
2. Every action has a `type` from the allowed list below. Unknown types are invalid.
3. Prefer Program~Entity refs over raw pixels. Use General~* when no catalog entity fits.
4. Variables as {name}. Declare user vars under `variables:` when needed.
5. Detection actions (imagesearch, ocr, findpixel) put found-path steps in
   `subactions` and miss-path steps in `elseactions`. Default outputs: foundX/foundY
   or ocrText.
6. Click/Key `state`: tap | down | up. Prefer `tap` unless holding.
7. Wait `time` is milliseconds (int or {var}).
8. Do not invent programs/items beyond the catalog. If an image is missing, use a
   TODO~Placeholder target and keep the scaffold valid.
9. Omit empty optional fields. Omit uid.
10. Macro name must be human-readable.

REFERENCE SYNTAX
- Points / search areas (optional cell range): Program~Name or Program~Name@r1,c1-r2,c2
- Image targets: Program~Item or Program~Item~Variant
- Tokens in the user request like @action:imagesearch, @macro:Name, @entity:Program~Name
  are hints — emit the corresponding wire fields, not the @ tokens."#;

const SYSTEM_PROMPT_FOOTER: &str = r#"
## Output
Return ONLY the macro YAML document, starting with `name:`."#;

// ── Import ──────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::{root_loop, Action, ActionKind, ScalarValue, GENERAL_PROGRAM};
    use sqyre_persist::{
        ensure_general_program, ProgramCatalog, ProgramItem, ProgramPoint, ProgramSearchArea,
    };

    fn demo_catalog() -> ProgramCatalog {
        let mut cat = ProgramCatalog::default();
        cat.set_resolution_key("1920x1080");
        let _ = ensure_general_program(&mut cat, &[(0, 0, 1920, 1080)]);
        cat.create_program("Demo").unwrap();
        cat.upsert_point(
            "Demo",
            ProgramPoint {
                name: "Spawn".into(),
                monitor: 1,
                x: ScalarValue::Int(10),
                y: ScalarValue::Int(20),
            },
        )
        .unwrap();
        cat.upsert_search_area(
            "Demo",
            ProgramSearchArea {
                name: "Board".into(),
                monitor: 1,
                left_x: ScalarValue::Int(0),
                top_y: ScalarValue::Int(0),
                right_x: ScalarValue::Int(100),
                bottom_y: ScalarValue::Int(100),
                rows: 1,
                cols: 1,
            },
        )
        .unwrap();
        cat.upsert_item(
            "Demo",
            ProgramItem {
                name: "OK".into(),
                ..Default::default()
            },
        )
        .unwrap();
        cat
    }

    fn sample_macro(name: &str) -> Macro {
        let mut m = Macro::new(name, 0, vec![]);
        m.root = root_loop(vec![Action::new(ActionKind::timed_wait(ScalarValue::Int(
            1,
        )))]);
        m
    }

    #[test]
    fn find_at_token_basic() {
        let t = "click @act";
        let incomplete = find_incomplete_at_token(t, t.chars().count()).unwrap();
        assert_eq!(incomplete.query, "act");
        assert_eq!(incomplete.start_char, 6);
    }

    #[test]
    fn find_at_token_rejects_email() {
        assert!(find_incomplete_at_token("user@dom", 8).is_none());
    }

    #[test]
    fn apply_completion_replaces_span() {
        let mut s = "use @ac".to_string();
        let cur = crate::widgets::autocomplete::replace_char_range(&mut s, 4, 7, "@action:click");
        assert_eq!(s, "use @action:click");
        assert_eq!(cur, s.chars().count());
    }

    #[test]
    fn filter_by_kind_and_needle() {
        let macros = [sample_macro("Buy Potion")];
        let cat = demo_catalog();
        let all = collect_suggestions(&macros, CatalogView::from(&cat));
        let actions = filter_suggestions(&all, "action:image", 20);
        assert!(actions.iter().any(|s| s.insert.contains("imagesearch")));
        assert!(actions.iter().all(|s| s.kind == SuggestionKind::Action));

        let ents = filter_suggestions(&all, "entity:Spawn", 20);
        assert!(ents.iter().any(|s| s.insert.contains("Demo~Spawn")));

        let macs = filter_suggestions(&all, "macro:Buy", 10);
        assert!(macs.iter().any(|s| s.insert == "@macro:Buy Potion"));
    }

    #[test]
    fn prompt_includes_all_wire_keys_and_catalog() {
        let macros = [sample_macro("Helper")];
        let cat = demo_catalog();
        let prompt = build_prompt(
            "Click the OK button on Demo",
            &macros,
            CatalogView::from(&cat),
        );
        for key in sqyre_domain::ActionType::ALL.iter().map(|t| t.key()) {
            assert!(
                prompt.contains(&format!("`{key}`")),
                "missing wire key {key} in prompt"
            );
        }
        assert!(prompt.contains("Helper"));
        assert!(prompt.contains(&format!("{GENERAL_PROGRAM}~")));
        assert!(prompt.contains("Demo~OK") || prompt.contains("Demo~Spawn"));
        assert!(prompt.contains("Click the OK button on Demo"));
        assert!(prompt.contains("Output ONLY") || prompt.contains("ONLY the macro YAML"));
    }

    #[test]
    fn strip_fences() {
        let raw = "```yaml\nname: X\nroot:\n  type: loop\n  name: root\n  count: 1\n```";
        let s = sqyre_validate::strip_yaml_fences(raw);
        assert!(s.starts_with("name:"));
        assert!(!s.contains("```"));
    }

    #[test]
    fn prepare_import_validates_and_renames() {
        let yaml = r#"
name: Demo Macro
globaldelay: 0
keyboarddelay: 25
mousedelay: 25
hotkey: []
root:
  type: loop
  name: root
  count: 1
  subactions:
    - type: wait
      time: 1
"#;
        let m = sqyre_validate::prepare_import_macro_yaml(yaml, &[]).unwrap();
        assert_eq!(m.name, "Demo Macro");

        let m2 = sqyre_validate::prepare_import_macro_yaml(yaml, &["Demo Macro".into()]).unwrap();
        assert_eq!(m2.name, "Demo Macro 2");
    }

    #[test]
    fn prepare_import_rejects_bad_root() {
        let yaml = r#"
name: Bad
root:
  type: wait
  time: 1
"#;
        let err = sqyre_validate::prepare_import_macro_yaml(yaml, &[])
            .unwrap_err()
            .to_string()
            .to_lowercase();
        assert!(err.contains("root") || err.contains("loop"), "{err}");
    }

    #[test]
    fn prepare_import_rejects_db_yaml() {
        let yaml = "macros: {}\nprograms: {}\n";
        let err = sqyre_validate::prepare_import_macro_yaml(yaml, &[])
            .unwrap_err()
            .to_string();
        assert!(err.contains("single macro"), "{err}");
    }

    #[test]
    fn unique_name_increments() {
        assert_eq!(sqyre_validate::unique_macro_name("A", &[]), "A");
        assert_eq!(sqyre_validate::unique_macro_name("A", &["A".into()]), "A 2");
        assert_eq!(
            sqyre_validate::unique_macro_name("A", &["A".into(), "A 2".into()]),
            "A 3"
        );
    }
}
