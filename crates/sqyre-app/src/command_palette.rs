//! App-wide command window (Ctrl/Cmd+K): add actions, jump to macros, open editors.

use crate::data_editor::helpers::is_editor_listed_program;
use crate::data_editor::EditorTab;
use crate::overlay_icons;
use crate::pickers::fuzzy_match_fold;
use crate::widgets::VectorIcon;
use crate::SqyreApp;
use eframe::egui::{self, Color32, CornerRadius, Sense};
use sqyre_domain::{action_type_table, Macro};
#[cfg(test)]
use sqyre_persist::ProgramCatalog;
use sqyre_persist::{CatalogView, OverlayButtonConfig};
use sqyre_ui_model::action_picker_category;

const WINDOW_ID: &str = "sqyre_command_palette";
const MAX_VISIBLE_ROWS: usize = 8;
/// Spotlight-like: about half the window wide, capped so wide monitors stay compact.
const WIDTH_FRACTION: f32 = 0.5;
const MAX_WIDTH: f32 = 600.0;
/// Sits in the upper fifth of the window rather than hugging the top edge.
const TOP_FRACTION: f32 = 0.18;
const MIN_TOP: f32 = 48.0;
const MAX_TOP: f32 = 180.0;
const CREATE_SCORE_PENALTY: u32 = 40;

/// Shell / palette / toolbar / shortcut actions — one dispatch via [`SqyreApp::run_command`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CommandKind {
    AddAction {
        type_key: String,
    },
    /// Open the Add Action picker (browse / filter all types).
    OpenAddActionPicker,
    OpenMacro {
        name: String,
    },
    NewMacro,
    OpenDataEditor,
    OpenEditorTab {
        tab: EditorTab,
    },
    OpenSettings,
    OpenVariables,
    OpenAiMacroBuilder,
    OpenYamlMacroBuilder,
    ShowMacroList,
    NewCatalogEntity {
        tab: EditorTab,
    },
    OpenProgram {
        name: String,
    },
    OpenCatalogEntity {
        tab: EditorTab,
        program: String,
        entity: String,
    },
    /// Tree edit ops (toolbar + shortcuts; not listed in the palette catalog).
    CopySelection,
    CutSelection,
    PasteClipboard,
    UndoTree,
    RedoTree,
    NudgeSelection {
        up: bool,
    },
}

#[derive(Debug, Clone)]
pub(crate) enum CommandIcon {
    Glyph(&'static str),
    Vector(VectorIcon),
}

#[derive(Debug, Clone)]
pub(crate) struct CommandItem {
    pub title: String,
    pub hint: String,
    pub icon: CommandIcon,
    pub kind: CommandKind,
    pub keywords: Vec<String>,
}

pub(crate) struct CommandSources<'a> {
    pub macros: &'a [Macro],
    pub catalog: CatalogView<'a>,
    pub overlay_buttons: &'a [OverlayButtonConfig],
    pub running: bool,
}

#[derive(Debug, Default)]
pub(crate) struct CommandPaletteUi {
    open: bool,
    query: String,
    selected: usize,
    focus_search: bool,
    scroll_selected: bool,
}

impl CommandPaletteUi {
    pub(crate) fn open_palette(&mut self) {
        self.open = true;
        self.query.clear();
        self.selected = 0;
        self.focus_search = true;
        self.scroll_selected = true;
    }

    pub(crate) fn close(&mut self) {
        self.open = false;
        self.query.clear();
        self.selected = 0;
        self.focus_search = false;
        self.scroll_selected = false;
    }

    pub(crate) fn toggle(&mut self) {
        if self.open {
            self.close();
        } else {
            self.open_palette();
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    pub(crate) fn show(
        &mut self,
        ctx: &egui::Context,
        commands: &[CommandItem],
        pending_scale: Option<&crate::widgets::ViewportScaleEvent>,
    ) -> Option<CommandKind> {
        if !self.open {
            return None;
        }

        let mut close = false;
        let mut run = None;
        let mut query_changed = false;

        // Full-screen hit target under the window: click outside dismisses.
        // `move_to_top` does not order layers that both want the top, so clicking
        // this target once would leave it above the window on every later open.
        // As a sublayer the window is always placed directly above it.
        let dismiss_id = egui::Id::new(format!("{WINDOW_ID}_dismiss"));
        ctx.set_sublayer(
            egui::LayerId::new(egui::Order::Foreground, dismiss_id),
            egui::LayerId::new(egui::Order::Foreground, egui::Id::new(WINDOW_ID)),
        );
        egui::Area::new(dismiss_id)
            .order(egui::Order::Foreground)
            .fixed_pos(ctx.content_rect().min)
            .interactable(true)
            .show(ctx, |ui| {
                let resp = ui.allocate_rect(ctx.content_rect(), Sense::click());
                if resp.clicked() {
                    close = true;
                }
            });

        let constrain = crate::widgets::dialog_constrain_rect(ctx);
        let width = (constrain.width() * WIDTH_FRACTION)
            .clamp(crate::widgets::FLOATER_MIN_PALETTE[0], MAX_WIDTH)
            .min(constrain.width());
        let top = (constrain.height() * TOP_FRACTION).clamp(MIN_TOP, MAX_TOP);
        let mut open = self.open;
        crate::widgets::fit_dialog_popup(
            egui::Window::new("Command palette")
                .title_bar(false)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_TOP, [0.0, top])
                .order(egui::Order::Foreground)
                .open(&mut open),
            ctx,
            egui::Id::new(WINDOW_ID),
            pending_scale,
        )
        .min_width(width)
        .max_width(width)
        .show(ctx, |ui| {
            let nav = crate::pickers::poll_list_nav(ui);
            if nav == crate::pickers::ListNavAction::Cancel {
                close = true;
                return;
            }

            let search_out = crate::widgets::search_field(
                ui,
                &mut self.query,
                crate::widgets::SearchFieldOpts {
                    hint: "Add action, open macro, new item…",
                    focus_id: None,
                    clearable: false,
                    stable_id: None,
                    trailing: None,
                },
            );
            if self.focus_search {
                search_out.response.request_focus();
                self.focus_search = false;
            }
            query_changed = search_out.changed;
            crate::widgets::section_separator(ui);

            let filtered = filter_ranked(&self.query, commands);
            if query_changed {
                self.selected = 0;
                self.scroll_selected = true;
            }
            if filtered.is_empty() {
                crate::widgets::list_vacancy(ui, &self.query, 0, "commands");
                return;
            }
            let before = self.selected;
            if crate::pickers::apply_list_nav(&mut self.selected, filtered.len(), nav) {
                run = Some(filtered[self.selected].kind.clone());
                return;
            }
            if self.selected != before {
                self.scroll_selected = true;
            }

            let row_h = crate::paint_metrics::list_row_height(ui);
            let row_pitch = row_h + ui.spacing().item_spacing.y;
            let rows = filtered.len().min(MAX_VISIBLE_ROWS) as f32;
            let screen_room = crate::widgets::dialog_constrain_rect(ui.ctx()).bottom()
                - ui.cursor().top()
                - ui.spacing().window_margin.bottomf();
            let list_h = (rows * row_pitch).min(screen_room.max(row_pitch));
            let list_w = crate::widgets::visible_width(ui);
            crate::widgets::show_dialog_scroll(ui, list_w, list_h, |ui| {
                crate::widgets::enable_dense_row_extend(ui);
                for (i, item) in filtered.iter().enumerate() {
                    let resp = command_row(ui, item, i == self.selected);
                    if resp.clicked() {
                        run = Some(item.kind.clone());
                    }
                    if i == self.selected && self.scroll_selected {
                        ui.scroll_to_rect(resp.rect, Some(egui::Align::Center));
                        self.scroll_selected = false;
                    }
                }
            });
        });
        if close || run.is_some() {
            self.close();
        } else {
            self.open = open;
        }
        run
    }
}

fn command_row(ui: &mut egui::Ui, item: &CommandItem, selected: bool) -> egui::Response {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let small = egui::TextStyle::Small.resolve(ui.style());
    let text_color = ui.visuals().text_color();
    let weak = ui.visuals().weak_text_color();
    let icon_side = font.size;
    let icon_galley = match &item.icon {
        CommandIcon::Glyph(glyph) => Some(ui.painter().layout_no_wrap(
            (*glyph).to_owned(),
            overlay_icons::glyph_font_id(font.size),
            text_color,
        )),
        CommandIcon::Vector(_) => None,
    };
    let icon_w = icon_galley.as_ref().map_or(icon_side, |g| g.size().x);
    let title_galley = ui
        .painter()
        .layout_no_wrap(item.title.clone(), font, text_color);
    let hint_galley = ui.painter().layout_no_wrap(item.hint.clone(), small, weak);
    // Claim intrinsic row width so a narrow palette H-scrolls instead of clipping.
    use crate::theme::{SPACE_2, SPACE_4, SPACE_8};
    let pad = SPACE_8;
    let icon_slot = icon_w.max(SPACE_8 + SPACE_8 + SPACE_4 + SPACE_2); // 22
    let title_gap = SPACE_8 + SPACE_8; // 16
    let hint_pad = SPACE_8 + SPACE_2; // 10
    let content_w =
        pad + icon_slot + pad + title_galley.size().x + title_gap + hint_galley.size().x + hint_pad;
    let row_w = ui.available_width().max(content_w);
    let (rect, resp) =
        ui.allocate_exact_size(crate::widgets::row_min_size(ui, row_w), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    resp.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, true, item.title.clone())
    });
    let hovered = resp.hovered();
    let hover_visuals = ui.visuals().widgets.hovered;
    let fill = if selected {
        crate::theme::accent_dim()
    } else if hovered {
        hover_visuals.weak_bg_fill
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, CornerRadius::same(4), fill);
    if hovered {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(4),
            hover_visuals.bg_stroke,
            egui::StrokeKind::Inside,
        );
    }
    let y = rect.center().y;
    let mut x = rect.left() + pad;
    if let Some(galley) = icon_galley {
        ui.painter()
            .galley(egui::pos2(x, y - galley.size().y * 0.5), galley, text_color);
    } else if let CommandIcon::Vector(icon) = &item.icon {
        let icon_rect = egui::Rect::from_min_size(
            egui::pos2(x, y - icon_side * 0.5),
            egui::Vec2::splat(icon_side),
        );
        icon.paint(ui.painter(), icon_rect, text_color);
    }
    x += icon_slot;
    ui.painter().galley(
        egui::pos2(x, y - title_galley.size().y * 0.5),
        title_galley,
        ui.visuals().text_color(),
    );
    let hint_pos = egui::pos2(
        rect.right() - hint_galley.size().x - hint_pad,
        y - hint_galley.size().y * 0.5,
    );
    ui.painter()
        .galley(hint_pos, hint_galley, ui.visuals().weak_text_color());
    resp
}

pub(crate) fn collect_commands(src: CommandSources<'_>) -> Vec<CommandItem> {
    let mut out = Vec::new();
    let has_macros = !src.macros.is_empty();
    let mutating = !src.running;

    push_nav(&mut out, has_macros);
    if mutating {
        out.push(item(
            "New Macro",
            "Go to",
            ph("plus"),
            CommandKind::NewMacro,
            &["create", "add", "macro"],
        ));
        push_new_entities(&mut out);
        if has_macros {
            out.push(item(
                "Add Action",
                "Browse",
                ph("plus"),
                CommandKind::OpenAddActionPicker,
                &["add", "action", "picker", "browse", "insert", "ctrl+a"],
            ));
            push_actions(&mut out);
        }
    }
    for m in src.macros {
        let mut keys = vec!["macro".into(), "open".into(), "goto".into()];
        keys.extend(m.tags.iter().cloned());
        out.push(CommandItem {
            title: m.name.clone(),
            hint: "Macro".into(),
            icon: ph("play"),
            kind: CommandKind::OpenMacro {
                name: m.name.clone(),
            },
            keywords: keys,
        });
    }
    push_catalog_entities(&mut out, src.catalog, src.overlay_buttons);
    out
}

/// One app destination. The palette lists every row. Rows with [`Self::menu_title`]
/// are also the toolbar builder menu, so a new builder is one entry here.
struct NavCommand {
    title: &'static str,
    hint: &'static str,
    icon: &'static str,
    kind: CommandKind,
    keywords: &'static [&'static str],
    needs_macros: bool,
    /// Toolbar builder-menu label. `None` keeps the row palette-only.
    menu_title: Option<&'static str>,
    menu_glyph: Option<&'static str>,
    /// Spaces between [`Self::menu_glyph`] and [`Self::menu_title`].
    menu_spaces: u8,
}

const NAV_BEFORE_TABS: &[NavCommand] = &[NavCommand {
    title: "Open Data Editor",
    hint: "Go to",
    icon: "folder",
    kind: CommandKind::OpenDataEditor,
    keywords: &["data", "editor", "catalog", "goto", "model"],
    needs_macros: false,
    menu_title: None,
    menu_glyph: None,
    menu_spaces: 0,
}];

const NAV_AFTER_TABS: &[NavCommand] = &[
    NavCommand {
        title: "Open Settings",
        hint: "Go to",
        icon: "gear",
        kind: CommandKind::OpenSettings,
        keywords: &["settings", "preferences", "options", "goto"],
        needs_macros: false,
        menu_title: None,
        menu_glyph: None,
        menu_spaces: 0,
    },
    NavCommand {
        title: "Open Variables",
        hint: "Go to",
        icon: "equals",
        kind: CommandKind::OpenVariables,
        keywords: &["variables", "vars", "goto"],
        needs_macros: true,
        menu_title: None,
        menu_glyph: None,
        menu_spaces: 0,
    },
    NavCommand {
        title: "Open AI Macro Builder",
        hint: "Go to",
        icon: "magic-wand",
        kind: CommandKind::OpenAiMacroBuilder,
        keywords: &["ai", "prompt", "generate", "import", "goto"],
        needs_macros: false,
        menu_title: Some("AI Macro Builder"),
        menu_glyph: Some(egui_phosphor::regular::SPARKLE),
        menu_spaces: 1,
    },
    NavCommand {
        title: "Open YAML Macro Builder",
        hint: "Go to",
        icon: "code",
        kind: CommandKind::OpenYamlMacroBuilder,
        keywords: &["yaml", "import", "schema", "goto"],
        needs_macros: false,
        menu_title: Some("YAML Macro Builder"),
        menu_glyph: Some("{}"),
        menu_spaces: 2,
    },
    NavCommand {
        title: "Show Macro List",
        hint: "Go to",
        icon: "list",
        kind: CommandKind::ShowMacroList,
        keywords: &["sidebar", "goto"],
        needs_macros: false,
        menu_title: None,
        menu_glyph: None,
        menu_spaces: 0,
    },
];

pub(crate) struct BuilderMenuEntry {
    pub label: String,
    pub kind: CommandKind,
}

/// Toolbar Macro Builders menu. Same rows the palette lists as "Open …".
pub(crate) fn builder_menu_entries() -> Vec<BuilderMenuEntry> {
    NAV_AFTER_TABS
        .iter()
        .filter_map(|cmd| {
            let title = cmd.menu_title?;
            let glyph = cmd.menu_glyph?;
            let gap = " ".repeat(usize::from(cmd.menu_spaces));
            Some(BuilderMenuEntry {
                label: format!("{glyph}{gap}{title}"),
                kind: cmd.kind.clone(),
            })
        })
        .collect()
}

fn push_nav_slice(out: &mut Vec<CommandItem>, cmds: &[NavCommand], has_macros: bool) {
    for cmd in cmds {
        if cmd.needs_macros && !has_macros {
            continue;
        }
        out.push(item(
            cmd.title,
            cmd.hint,
            ph(cmd.icon),
            cmd.kind.clone(),
            cmd.keywords,
        ));
    }
}

fn push_nav(out: &mut Vec<CommandItem>, has_macros: bool) {
    push_nav_slice(out, NAV_BEFORE_TABS, has_macros);
    for tab in EditorTab::menu_order() {
        out.push(item(
            &format!("Open {}", tab.label()),
            "Go to",
            CommandIcon::Glyph(tab.icon()),
            CommandKind::OpenEditorTab { tab },
            tab.palette_keywords(),
        ));
    }
    push_nav_slice(out, NAV_AFTER_TABS, has_macros);
}

fn push_new_entities(out: &mut Vec<CommandItem>) {
    for tab in EditorTab::menu_order() {
        let Some(title) = tab.new_entity_title() else {
            continue;
        };
        let mut keys = vec!["create".into(), "add".into(), "new".into()];
        keys.extend(
            tab.palette_keywords()
                .iter()
                .filter(|word| **word != "goto")
                .map(|word| (*word).to_string()),
        );
        out.push(CommandItem {
            title,
            hint: "Data Editor".into(),
            icon: ph("plus"),
            kind: CommandKind::NewCatalogEntity { tab },
            keywords: keys,
        });
    }
}

fn push_actions(out: &mut Vec<CommandItem>) {
    for meta in action_type_table() {
        let category = action_picker_category(meta.type_key);
        out.push(CommandItem {
            title: format!("Add {}", meta.label),
            hint: "Action".into(),
            icon: action_icon(meta.type_key),
            kind: CommandKind::AddAction {
                type_key: meta.type_key.to_string(),
            },
            keywords: vec![
                meta.type_key.to_string(),
                meta.label.to_string(),
                category.to_string(),
                meta.description.to_string(),
                "action".into(),
                "add".into(),
            ],
        });
    }
}

fn push_catalog_entities(
    out: &mut Vec<CommandItem>,
    catalog: CatalogView<'_>,
    overlay_buttons: &[OverlayButtonConfig],
) {
    // Every editor tab is named here. A new tab fails to compile until it says
    // which catalog rows (if any) the palette should open.
    for tab in EditorTab::menu_order() {
        match tab {
            EditorTab::Programs => push_programs(out, catalog),
            EditorTab::Items => push_program_rows(out, catalog, tab, "Item", |prog| {
                prog.items
                    .iter()
                    .map(|(k, it)| (k.clone(), nonempty_or(it.name.as_str(), k), it.tags.clone()))
                    .collect()
            }),
            EditorTab::Masks => push_program_rows(out, catalog, tab, "Mask", |prog| {
                prog.masks
                    .iter()
                    .map(|(k, mask)| (k.clone(), nonempty_or(mask.name.as_str(), k), Vec::new()))
                    .collect()
            }),
            EditorTab::Points => {
                let res = catalog.resolution_key().to_string();
                push_program_rows(out, catalog, tab, "Point", move |prog| {
                    let Some(points) = prog
                        .points
                        .get(res.as_str())
                        .or_else(|| prog.points.values().next())
                    else {
                        return Vec::new();
                    };
                    points
                        .iter()
                        .map(|(k, pt)| (k.clone(), nonempty_or(pt.name.as_str(), k), Vec::new()))
                        .collect()
                });
            }
            EditorTab::SearchAreas => {
                let res = catalog.resolution_key().to_string();
                push_program_rows(out, catalog, tab, "Search Area", move |prog| {
                    let Some(areas) = prog
                        .search_areas
                        .get(res.as_str())
                        .or_else(|| prog.search_areas.values().next())
                    else {
                        return Vec::new();
                    };
                    areas
                        .iter()
                        .map(|(k, area)| {
                            (k.clone(), nonempty_or(area.name.as_str(), k), Vec::new())
                        })
                        .collect()
                });
            }
            EditorTab::Atlases => push_program_rows(out, catalog, tab, "Atlas", |prog| {
                prog.atlases
                    .iter()
                    .map(|(k, atlas)| (k.clone(), nonempty_or(atlas.name.as_str(), k), Vec::new()))
                    .collect()
            }),
            EditorTab::Overlay => push_overlay_buttons(out, overlay_buttons),
            EditorTab::ScreenCap | EditorTab::MatchCheck => {}
        }
    }
}

fn push_programs(out: &mut Vec<CommandItem>, catalog: CatalogView<'_>) {
    for name in catalog.program_names() {
        if !is_editor_listed_program(name) {
            continue;
        }
        out.push(CommandItem {
            title: name.clone(),
            hint: "Program".into(),
            icon: CommandIcon::Glyph(EditorTab::Programs.icon()),
            kind: CommandKind::OpenProgram { name: name.clone() },
            keywords: vec!["program".into(), "goto".into()],
        });
    }
}

fn push_program_rows(
    out: &mut Vec<CommandItem>,
    catalog: CatalogView<'_>,
    tab: EditorTab,
    kind_label: &'static str,
    mut rows: impl FnMut(&sqyre_persist::ProgramData) -> Vec<(String, String, Vec<String>)>,
) {
    let icon = CommandIcon::Glyph(tab.icon());
    for name in catalog.program_names() {
        if !is_editor_listed_program(name) {
            continue;
        }
        let Some(prog) = catalog.get(name) else {
            continue;
        };
        push_named_map(
            out,
            name,
            tab,
            kind_label,
            icon.clone(),
            rows(prog).into_iter(),
        );
    }
}

fn push_overlay_buttons(out: &mut Vec<CommandItem>, overlay_buttons: &[OverlayButtonConfig]) {
    for btn in overlay_buttons {
        let title = btn.display_name().to_string();
        let program = if btn.program.is_empty() {
            "Overlay".to_string()
        } else {
            btn.program.clone()
        };
        out.push(CommandItem {
            title,
            hint: format!("Overlay · {program}"),
            icon: CommandIcon::Glyph(overlay_icons::resolve(&btn.icon).glyph),
            kind: CommandKind::OpenCatalogEntity {
                tab: EditorTab::Overlay,
                program: btn.program.clone(),
                entity: btn.id.clone(),
            },
            keywords: vec![
                "overlay".into(),
                "button".into(),
                btn.macro_name.clone(),
                btn.id.clone(),
            ],
        });
    }
}

fn push_named_map(
    out: &mut Vec<CommandItem>,
    program: &str,
    tab: EditorTab,
    kind_label: &'static str,
    icon: CommandIcon,
    rows: impl Iterator<Item = (String, String, Vec<String>)>,
) {
    for (key, display, tags) in rows {
        let mut keywords = vec![
            kind_label.to_ascii_lowercase(),
            program.to_string(),
            key.clone(),
            "goto".into(),
        ];
        keywords.extend(tags);
        out.push(CommandItem {
            title: display,
            hint: format!("{kind_label} · {program}"),
            icon: icon.clone(),
            kind: CommandKind::OpenCatalogEntity {
                tab,
                program: program.to_string(),
                entity: key,
            },
            keywords,
        });
    }
}

fn nonempty_or<'a>(name: &'a str, key: &'a str) -> String {
    if name.trim().is_empty() {
        key.to_string()
    } else {
        name.to_string()
    }
}

fn item(
    title: &str,
    hint: &str,
    icon: CommandIcon,
    kind: CommandKind,
    keywords: &[&str],
) -> CommandItem {
    CommandItem {
        title: title.into(),
        hint: hint.into(),
        icon,
        kind,
        keywords: keywords.iter().map(|s| (*s).to_string()).collect(),
    }
}

fn ph(id: &str) -> CommandIcon {
    CommandIcon::Glyph(overlay_icons::resolve(id).glyph)
}

fn action_icon(type_key: &str) -> CommandIcon {
    if let Some(icon) = VectorIcon::for_type(type_key) {
        return CommandIcon::Vector(icon);
    }
    ph(match type_key {
        "click" => "mouse",
        "key" => "key",
        "type" => "keyboard",
        "ocr" => "text-aa",
        "findpixel" => "drop",
        "setvariable" => "equals",
        "savevariable" => "floppy-disk",
        "loop" | "while" => "arrows-clockwise",
        "loopjump" => "stop",
        "foreachrow" => "list-bullets",
        "conditional" => "question",
        "wait" => "timer",
        "focuswindow" => "app-window",
        "runmacro" => "play",
        "navigateselect" => "crosshair",
        "navigatekey" => "key",
        _ => "plus",
    })
}

/// Empty query keeps collect-order static commands only (no macros / catalog entities).
pub(crate) fn filter_ranked<'a>(query: &str, items: &'a [CommandItem]) -> Vec<&'a CommandItem> {
    let q = query.trim();
    if q.is_empty() {
        return items
            .iter()
            .filter(|item| is_static_command(&item.kind))
            .collect();
    }
    let mut ranked: Vec<(u32, &CommandItem)> = items
        .iter()
        .filter_map(|item| {
            best_score(q, &item.title, &item.hint, &item.keywords)
                .map(|s| (s.saturating_add(create_score_penalty(&item.kind)), item))
        })
        .collect();
    ranked.sort_by(|(sa, a), (sb, b)| {
        sa.cmp(sb)
            .then_with(|| kind_priority(&a.kind).cmp(&kind_priority(&b.kind)))
            .then_with(|| {
                a.title
                    .to_ascii_lowercase()
                    .cmp(&b.title.to_ascii_lowercase())
            })
    });
    ranked.into_iter().map(|(_, item)| item).collect()
}

/// Create commands lose to equally-scored open/goto commands.
fn create_score_penalty(kind: &CommandKind) -> u32 {
    match kind {
        CommandKind::NewMacro | CommandKind::NewCatalogEntity { .. } => CREATE_SCORE_PENALTY,
        _ => 0,
    }
}

fn kind_priority(kind: &CommandKind) -> u8 {
    match kind {
        CommandKind::OpenDataEditor => 0,
        CommandKind::OpenEditorTab { .. } => 1,
        CommandKind::OpenProgram { .. } | CommandKind::OpenCatalogEntity { .. } => 2,
        CommandKind::OpenMacro { .. } => 3,
        // Browse picker / Go-to panels beat individual "Add …" type commands on ties.
        CommandKind::OpenAddActionPicker
        | CommandKind::OpenSettings
        | CommandKind::OpenVariables
        | CommandKind::OpenAiMacroBuilder
        | CommandKind::OpenYamlMacroBuilder
        | CommandKind::ShowMacroList => 4,
        CommandKind::AddAction { .. } => 5,
        CommandKind::NewMacro | CommandKind::NewCatalogEntity { .. } => 6,
        // Toolbar/shortcut-only — never scored in the palette catalog.
        CommandKind::CopySelection
        | CommandKind::CutSelection
        | CommandKind::PasteClipboard
        | CommandKind::UndoTree
        | CommandKind::RedoTree
        | CommandKind::NudgeSelection { .. } => 7,
    }
}

fn is_static_command(kind: &CommandKind) -> bool {
    match kind {
        CommandKind::OpenEditorTab { tab } => {
            matches!(tab, EditorTab::ScreenCap | EditorTab::MatchCheck)
        }
        CommandKind::AddAction { .. }
        | CommandKind::OpenAddActionPicker
        | CommandKind::NewMacro
        | CommandKind::OpenDataEditor
        | CommandKind::OpenSettings
        | CommandKind::OpenVariables
        | CommandKind::OpenAiMacroBuilder
        | CommandKind::OpenYamlMacroBuilder
        | CommandKind::ShowMacroList
        | CommandKind::NewCatalogEntity { .. }
        | CommandKind::CopySelection
        | CommandKind::CutSelection
        | CommandKind::PasteClipboard
        | CommandKind::UndoTree
        | CommandKind::RedoTree
        | CommandKind::NudgeSelection { .. } => true,
        CommandKind::OpenMacro { .. }
        | CommandKind::OpenProgram { .. }
        | CommandKind::OpenCatalogEntity { .. } => false,
    }
}

fn best_score(query: &str, title: &str, hint: &str, keywords: &[String]) -> Option<u32> {
    let mut best = score_field(query, title);
    if let Some(s) = score_field(query, hint) {
        best = Some(best.map_or(s + 5, |b| b.min(s + 5)));
    }
    for k in keywords {
        if let Some(s) = score_field(query, k) {
            best = Some(best.map_or(s + 15, |b| b.min(s + 15)));
        }
    }
    best
}

fn score_field(query: &str, haystack: &str) -> Option<u32> {
    if !fuzzy_match_fold(query, haystack) {
        return None;
    }
    let h: String = haystack.chars().flat_map(char::to_lowercase).collect();
    let n: String = query.chars().flat_map(char::to_lowercase).collect();
    if h == n {
        return Some(0);
    }
    if h.starts_with(&n) {
        return Some(10);
    }
    if h.split(|c: char| !c.is_alphanumeric())
        .any(|w| !w.is_empty() && w.starts_with(&n))
    {
        return Some(20);
    }
    Some(100 + u32::try_from(h.len().saturating_sub(n.len())).unwrap_or(u32::MAX))
}

impl SqyreApp {
    /// Dispatch a shell command from the palette, toolbar, or shortcuts.
    pub(crate) fn run_command(&mut self, ctx: &egui::Context, kind: CommandKind) {
        match kind {
            CommandKind::AddAction { type_key } => {
                let Some(action) = self.add_action_picker.create_action(&type_key) else {
                    return;
                };
                let anchor = ctx
                    .pointer_interact_pos()
                    .unwrap_or_else(|| ctx.content_rect().center());
                self.insert_blank_action(action, anchor);
            }
            CommandKind::OpenAddActionPicker => {
                self.add_action_picker.open();
                self.shell
                    .open_main_right(crate::app_shell::MainRight::AddAction);
            }
            CommandKind::OpenMacro { name } => {
                self.shell
                    .open_main_right(crate::app_shell::MainRight::MacroList);
                self.macro_list.open = true;
                self.select_macro_by_name(&name);
            }
            CommandKind::NewMacro => self.create_macro(),
            CommandKind::OpenDataEditor => {
                self.shell
                    .open_mode(crate::app_shell::ShellMode::DataEditor);
                self.data_editor.request_open(ctx);
            }
            CommandKind::OpenEditorTab { tab } => {
                self.shell
                    .open_mode(crate::app_shell::ShellMode::DataEditor);
                self.data_editor.open_tab(
                    ctx,
                    tab,
                    &self.workspace.catalog,
                    self.settings_ui.settings(),
                );
            }
            CommandKind::OpenSettings => {
                self.shell.open_mode(crate::app_shell::ShellMode::Settings);
                self.settings_ui.request_open(ctx);
            }
            CommandKind::OpenVariables => {
                self.variables_panel.open = true;
                self.shell
                    .open_main_right(crate::app_shell::MainRight::Variables);
            }
            CommandKind::OpenAiMacroBuilder => {
                // Builders share the middle pane; only one at a time.
                self.macro_yaml_builder.open = false;
                self.macro_prompt_builder.open_builder();
            }
            CommandKind::OpenYamlMacroBuilder => {
                // Builders share the middle pane; only one at a time.
                self.macro_prompt_builder.open = false;
                if self
                    .run_session
                    .state
                    .running
                    .load(std::sync::atomic::Ordering::SeqCst)
                {
                    *self.run_session.state.status.lock() =
                        "Cannot open YAML Macro Builder while a macro is running.".into();
                } else {
                    let selected = self.workspace.macros.get(self.workspace.selected_macro);
                    self.macro_yaml_builder.open_builder(selected);
                }
            }
            CommandKind::ShowMacroList => {
                self.shell
                    .open_main_right(crate::app_shell::MainRight::MacroList);
                self.macro_list.open = true;
            }
            CommandKind::NewCatalogEntity { tab } => {
                self.shell
                    .open_mode(crate::app_shell::ShellMode::DataEditor);
                self.refresh_focused_program_hint();
                let pending = self.viewport_scale.pending;
                self.data_editor
                    .open_new(tab, crate::data_editor_ctx!(self, ctx, pending.as_ref()));
            }
            CommandKind::OpenProgram { name } => {
                self.shell
                    .open_mode(crate::app_shell::ShellMode::DataEditor);
                self.data_editor.open_program(
                    ctx,
                    &name,
                    &self.workspace.catalog,
                    self.settings_ui.settings(),
                );
            }
            CommandKind::OpenCatalogEntity {
                tab,
                program,
                entity,
            } => {
                self.shell
                    .open_mode(crate::app_shell::ShellMode::DataEditor);
                self.data_editor.open_entity(
                    ctx,
                    tab,
                    &program,
                    &entity,
                    &self.workspace.catalog,
                    self.settings_ui.settings(),
                );
            }
            CommandKind::CopySelection => {
                let _ = self.copy_selection(ctx);
            }
            CommandKind::CutSelection => {
                let _ = self.cut_selection(ctx);
            }
            CommandKind::PasteClipboard => {
                let _ = self.paste_clipboard();
            }
            CommandKind::UndoTree => {
                self.undo_tree();
            }
            CommandKind::RedoTree => {
                self.redo_tree();
            }
            CommandKind::NudgeSelection { up } => {
                let _ = self.nudge_selection(up);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::TEMPORARY_PROGRAM;
    use sqyre_persist::{ProgramData, ProgramItem};
    use std::collections::BTreeMap;

    fn sources<'a>(
        macros: &'a [Macro],
        catalog: &'a ProgramCatalog,
        overlay: &'a [OverlayButtonConfig],
        running: bool,
    ) -> CommandSources<'a> {
        CommandSources {
            macros,
            catalog: catalog.into(),
            overlay_buttons: overlay,
            running,
        }
    }

    /// Catalog with program "Game" containing item "Health Flask".
    fn game_catalog(item_tags: &[&str]) -> ProgramCatalog {
        let mut catalog = ProgramCatalog::default();
        catalog.programs_mut().insert(
            "Game".into(),
            ProgramData {
                name: "Game".into(),
                items: BTreeMap::from([(
                    "Flask".into(),
                    ProgramItem {
                        name: "Health Flask".into(),
                        tags: item_tags.iter().map(|t| t.to_string()).collect(),
                        ..Default::default()
                    },
                )]),
                ..Default::default()
            },
        );
        catalog
    }

    fn titles(query: &str, items: &[CommandItem]) -> Vec<String> {
        filter_ranked(query, items)
            .iter()
            .map(|i| i.title.clone())
            .collect()
    }

    #[test]
    fn empty_query_excludes_macros_and_entities() {
        let macros = vec![Macro::new("Farm gold", 0, vec![])];
        let catalog = game_catalog(&[]);
        let items = collect_commands(sources(&macros, &catalog, &[], false));
        let shown = titles("", &items);
        assert!(shown.iter().any(|t| t == "Add Click"));
        assert!(shown.iter().any(|t| t == "New Item"));
        assert!(shown.iter().any(|t| t == "Open Data Editor"));
        assert!(shown.iter().any(|t| t == "Open Screen Cap"));
        assert!(shown.iter().any(|t| t == "Open Match Check"));
        assert!(!shown.iter().any(|t| t == "Open Items"));
        assert!(!shown.iter().any(|t| t == "Farm gold"));
        assert!(!shown.iter().any(|t| t == "Health Flask"));
        assert!(!shown.iter().any(|t| t == "Game"));
    }

    #[test]
    fn screencap_and_matchcheck_match() {
        let catalog = ProgramCatalog::default();
        let items = collect_commands(sources(&[], &catalog, &[], false));
        assert!(titles("screencap", &items)
            .iter()
            .any(|t| t == "Open Screen Cap"));
        assert!(titles("matchcheck", &items)
            .iter()
            .any(|t| t == "Open Match Check"));
    }

    #[test]
    fn desktop_tool_open_titles_use_tab_labels() {
        assert_eq!(
            format!("Open {}", EditorTab::ScreenCap.label()),
            "Open Screen Cap"
        );
        assert_eq!(
            format!("Open {}", EditorTab::MatchCheck.label()),
            "Open Match Check"
        );
        assert!(EditorTab::ScreenCap.is_desktop_only());
        assert!(EditorTab::MatchCheck.is_desktop_only());
    }

    #[test]
    fn clk_ranks_add_click() {
        let macros = vec![Macro::new("demo", 0, vec![])];
        let catalog = ProgramCatalog::default();
        let items = collect_commands(sources(&macros, &catalog, &[], false));
        let shown = titles("clk", &items);
        assert_eq!(shown.first().map(String::as_str), Some("Add Click"));
    }

    #[test]
    fn new_itm_matches_new_item() {
        let catalog = ProgramCatalog::default();
        let items = collect_commands(sources(&[], &catalog, &[], false));
        let shown = titles("new itm", &items);
        assert_eq!(shown.first().map(String::as_str), Some("New Item"));
    }

    #[test]
    fn typing_model_kind_opens_editor_before_create() {
        let catalog = game_catalog(&[]);
        let items = collect_commands(sources(&[], &catalog, &[], false));
        let shown = titles("item", &items);
        assert_eq!(shown.first().map(String::as_str), Some("Open Items"));
        let new_at = shown.iter().position(|t| t == "New Item");
        let flask_at = shown.iter().position(|t| t == "Health Flask");
        assert!(new_at.is_some() && flask_at.is_some());
        assert!(flask_at < new_at);
    }

    #[test]
    fn typing_model_name_opens_entity_before_create() {
        let catalog = game_catalog(&[]);
        let items = collect_commands(sources(&[], &catalog, &[], false));
        let shown = titles("heal", &items);
        assert_eq!(shown.first().map(String::as_str), Some("Health Flask"));
    }

    #[test]
    fn typing_model_opens_data_editor_before_create() {
        let catalog = ProgramCatalog::default();
        let items = collect_commands(sources(&[], &catalog, &[], false));
        let shown = titles("model", &items);
        assert_eq!(shown.first().map(String::as_str), Some("Open Data Editor"));
        let first_new = shown.iter().position(|t| t.starts_with("New "));
        assert!(first_new.is_some_and(|i| i > 0));
    }

    #[test]
    fn heal_matches_item_entity() {
        let catalog = game_catalog(&["healing"]);
        let items = collect_commands(sources(&[], &catalog, &[], false));
        let shown = titles("heal", &items);
        assert!(shown.iter().any(|t| t == "Health Flask"));
    }

    #[test]
    fn prefix_beats_subsequence() {
        let items = vec![
            item(
                "Acyclic",
                "Other",
                ph("question"),
                CommandKind::ShowMacroList,
                &[],
            ),
            item(
                "Click",
                "Action",
                ph("question"),
                CommandKind::ShowMacroList,
                &[],
            ),
        ];
        let shown = titles("cli", &items);
        assert_eq!(shown.first().map(String::as_str), Some("Click"));
    }

    /// Toolbar + shortcut tree/shell ops share these `CommandKind`s via `run_command`
    /// and must not appear as palette catalog rows (priority 7 / not collected).
    fn shell_tree_dispatch_kinds() -> [CommandKind; 8] {
        [
            CommandKind::CopySelection,
            CommandKind::CutSelection,
            CommandKind::PasteClipboard,
            CommandKind::UndoTree,
            CommandKind::RedoTree,
            CommandKind::NudgeSelection { up: true },
            CommandKind::NudgeSelection { up: false },
            CommandKind::OpenAddActionPicker,
        ]
    }

    #[test]
    fn shell_tree_kinds_are_static_and_absent_from_palette_catalog() {
        for kind in shell_tree_dispatch_kinds() {
            assert!(
                is_static_command(&kind),
                "{kind:?} must be a static shell command"
            );
            assert_eq!(
                kind_priority(&kind),
                match &kind {
                    CommandKind::OpenAddActionPicker => 4,
                    _ => 7,
                },
                "{kind:?} priority"
            );
        }
        let macros = vec![Macro::new("demo", 0, vec![])];
        let catalog = ProgramCatalog::default();
        let items = collect_commands(sources(&macros, &catalog, &[], false));
        for kind in shell_tree_dispatch_kinds() {
            if matches!(kind, CommandKind::OpenAddActionPicker) {
                assert!(
                    items.iter().any(|i| i.kind == kind),
                    "Add Action browse stays in the palette catalog"
                );
                continue;
            }
            assert!(
                !items
                    .iter()
                    .any(|i| std::mem::discriminant(&i.kind) == std::mem::discriminant(&kind)),
                "tree op {kind:?} must not be a palette catalog row"
            );
        }
    }

    #[test]
    fn shell_tree_kinds_dispatch_through_run_command() {
        let ctx = egui::Context::default();
        let mut app = crate::SqyreApp::for_docs();
        for kind in shell_tree_dispatch_kinds() {
            // Smoke: each shared kind has a `run_command` arm (no panic).
            app.run_command(&ctx, kind);
        }
        app.run_command(&ctx, CommandKind::OpenVariables);
        assert!(
            app.variables_panel.open,
            "OpenVariables must go through the same dispatch as the toolbar"
        );
    }

    #[test]
    fn editor_menu_and_builder_menu_are_palette_commands() {
        let macros = vec![Macro::new("demo", 0, vec![])];
        let catalog = ProgramCatalog::default();
        let items = collect_commands(sources(&macros, &catalog, &[], false));
        for tab in EditorTab::menu_order() {
            let open = format!("Open {}", tab.label());
            assert!(
                items.iter().any(|item| item.title == open),
                "palette is missing {open}"
            );
            if let Some(create) = tab.new_entity_title() {
                assert!(
                    items.iter().any(|item| item.title == create),
                    "palette is missing {create}"
                );
            }
        }
        let menu = builder_menu_entries();
        assert_eq!(
            menu.iter()
                .map(|entry| entry.label.clone())
                .collect::<Vec<_>>(),
            vec![
                format!("{} AI Macro Builder", egui_phosphor::regular::SPARKLE),
                "{}  YAML Macro Builder".to_string(),
            ]
        );
        for entry in &menu {
            assert!(
                items.iter().any(|item| item.kind == entry.kind),
                "palette is missing builder command {}",
                entry.label
            );
        }
    }

    #[test]
    fn running_omits_mutating_commands() {
        let macros = vec![Macro::new("demo", 0, vec![])];
        let catalog = ProgramCatalog::default();
        let items = collect_commands(sources(&macros, &catalog, &[], true));
        assert!(!items
            .iter()
            .any(|i| matches!(i.kind, CommandKind::AddAction { .. })));
        assert!(!items
            .iter()
            .any(|i| matches!(i.kind, CommandKind::OpenAddActionPicker)));
        assert!(!items
            .iter()
            .any(|i| matches!(i.kind, CommandKind::NewMacro)));
        assert!(!items
            .iter()
            .any(|i| matches!(i.kind, CommandKind::NewCatalogEntity { .. })));
        assert!(items
            .iter()
            .any(|i| matches!(i.kind, CommandKind::OpenDataEditor)));
    }

    #[test]
    fn typing_add_action_opens_browse_picker_first() {
        let macros = vec![Macro::new("demo", 0, vec![])];
        let catalog = ProgramCatalog::default();
        let items = collect_commands(sources(&macros, &catalog, &[], false));
        let shown = titles("add action", &items);
        assert_eq!(shown.first().map(String::as_str), Some("Add Action"));
        assert!(matches!(
            items
                .iter()
                .find(|i| i.title == "Add Action")
                .map(|i| &i.kind),
            Some(CommandKind::OpenAddActionPicker)
        ));
    }

    #[test]
    fn typing_settings_ranks_open_settings() {
        let catalog = ProgramCatalog::default();
        let items = collect_commands(sources(&[], &catalog, &[], false));
        let shown = titles("settings", &items);
        assert_eq!(shown.first().map(String::as_str), Some("Open Settings"));
    }

    #[test]
    fn typing_variables_ranks_open_variables() {
        let macros = vec![Macro::new("demo", 0, vec![])];
        let catalog = ProgramCatalog::default();
        let items = collect_commands(sources(&macros, &catalog, &[], false));
        let shown = titles("variables", &items);
        assert_eq!(shown.first().map(String::as_str), Some("Open Variables"));
    }

    #[test]
    fn temporary_program_is_omitted() {
        let mut catalog = game_catalog(&[]);
        catalog.create_program(TEMPORARY_PROGRAM).unwrap();
        let items = collect_commands(sources(&[], &catalog, &[], false));
        assert!(!items.iter().any(|i| i.title == TEMPORARY_PROGRAM
            || matches!(&i.kind, CommandKind::OpenProgram { name } if name == TEMPORARY_PROGRAM)
            || matches!(&i.kind, CommandKind::OpenCatalogEntity { program, .. } if program == TEMPORARY_PROGRAM)));
        assert!(titles("game", &items).iter().any(|t| t == "Game"));
    }

    #[test]
    fn palette_icon_ids_exist_in_phosphor_catalog() {
        for id in [
            "plus",
            "play",
            "folder",
            "camera",
            "gear",
            "equals",
            "list",
            "image",
            "map-pin",
            "selection",
            "circle-dashed",
            "grid-four",
            "stack",
            "square",
            "mouse",
            "key",
            "keyboard",
            "magnifying-glass",
            "text-aa",
            "drop",
            "floppy-disk",
            "arrows-clockwise",
            "stop",
            "list-bullets",
            "question",
            "timer",
            "pause",
            "app-window",
            "crosshair",
        ] {
            assert_eq!(
                overlay_icons::resolve(id).id,
                id,
                "unknown phosphor id {id}"
            );
        }
    }
}
