//! Form field helpers (text, search, combo).
use crate::help;
use crate::text::elide::{combo_text_elided, text_hover_if};
use crate::text::fuzzy_match_fold;
use egui;
use std::hash::Hash;

use super::combo::{show_combo_ui, show_flush_combo_scroll, ComboUiOpts};

/// Callback for option (and closed-button) hover in [`searchable_combo`].
pub(crate) type ComboOptionHover<'a> = dyn FnMut(&mut egui::Ui, &egui::Response, &str) + 'a;

/// Leading icon for combo options / closed selection in [`searchable_combo`].
pub(crate) type ComboOptionIcon<'a> =
    dyn FnMut(&egui::Context, &str) -> Option<egui::TextureHandle> + 'a;

/// Display-only label transform for combo options and the closed button in
/// [`searchable_combo`] — e.g. appending a count ("Demo Program (3)").
/// Fuzzy matching and the stored `value` still use the raw option string.
pub(crate) type ComboOptionLabel<'a> = dyn FnMut(&str) -> String + 'a;

/// Popup list height for searchable combos (egui default [`Spacing::combo_height`] is only 200).
///
/// Sized from the window so long catalogs (programs, masks, macros) stay easy to browse.
/// Does not use [`Ui::available_height`] — that is usually one form row when the combo is closed.
fn searchable_combo_popup_height(ctx: &egui::Context) -> f32 {
    const MIN: f32 = 320.0;
    (ctx.content_rect().height() * 0.55).max(MIN)
}

/// Options for [`searchable_combo`].
pub(crate) struct SearchableComboOpts<'a> {
    /// Options shown in the popup list.
    pub options: &'a [String],
    /// Closed-button label while `value` is empty.
    pub(crate) empty_text: &'a str,
    /// `Some` offers an empty-string option with that label.
    pub(crate) none_label: Option<&'a str>,
    /// Fixed button/popup width; `None` = content/row width.
    pub width: Option<f32>,
    /// Per-option hover callback (also on the closed button when `value` is
    /// non-empty). Use for image/preview tooltips while browsing the popup.
    pub(crate) on_option_hover: Option<&'a mut ComboOptionHover<'a>>,
    /// Leading icon drawn on each option row and, when `closed_icon` is set,
    /// beside the closed button.
    pub(crate) option_icon: Option<&'a mut ComboOptionIcon<'a>>,
    /// Paint the selected option's icon beside the closed button too. Turn
    /// off when an adjacent control already shows the selection's icon.
    pub(crate) closed_icon: bool,
    /// Display label transform (counts, decorations); `None` shows the raw option.
    pub option_label: Option<&'a mut ComboOptionLabel<'a>>,
}

/// Leading icon, label, and hover tip of a labeled field.
#[derive(Clone, Copy)]
pub(crate) struct FieldLabel<'a> {
    pub icon: &'a str,
    pub label: &'a str,
    pub help: &'a str,
}

/// Labeled [`searchable_combo`]: icon pair, hover tip, optional trailing control.
///
/// Writes `value` in place. Returns whether the selection changed.
/// `trailing` is the add button on atlas membership; omit when unused.
///
/// [`super::wrap_unit`] may probe the pair body before painting it, so `opts`
/// is rebuilt each call (callbacks re-borrowed) and `id_salt` must be `Copy`.
pub(crate) fn labeled_searchable_combo(
    ui: &mut egui::Ui,
    field: FieldLabel<'_>,
    id_salt: impl Hash + std::fmt::Debug + Copy,
    value: &mut String,
    opts: SearchableComboOpts<'_>,
    mut trailing: Option<&mut dyn FnMut(&mut egui::Ui)>,
) -> bool {
    let FieldLabel {
        icon,
        label,
        help: help_text,
    } = field;
    let before = value.clone();
    let mut opts = Some(opts);
    crate::layout::pair_labeled(ui, icon, label, |ui| {
        // wrap_unit probes with an invisible child before the real paint. Keep
        // callback slots for the visible pass; the probe only needs sizing.
        let pass = if !ui.is_visible() {
            let o = opts.as_ref().expect("labeled_searchable_combo opts");
            SearchableComboOpts {
                options: o.options,
                empty_text: o.empty_text,
                none_label: o.none_label,
                width: o.width,
                on_option_hover: None,
                option_icon: None,
                closed_icon: o.closed_icon,
                option_label: None,
            }
        } else {
            opts.take().expect("labeled_searchable_combo visible pass")
        };
        help::tip(searchable_combo(ui, id_salt, value, pass), help_text);
        if let Some(slot) = trailing.as_mut() {
            slot(ui);
        }
    });
    *value != before
}

/// Searchable combo for unbounded / growing option lists (programs, masks, macros, …).
///
/// Uses fuzzy subsequence matching. Returns the combo button response;
/// `changed` is set when the selection changes.
pub(crate) fn searchable_combo(
    ui: &mut egui::Ui,
    id_salt: impl Hash + std::fmt::Debug,
    value: &mut String,
    opts: SearchableComboOpts<'_>,
) -> egui::Response {
    let SearchableComboOpts {
        options,
        empty_text,
        none_label,
        width,
        mut on_option_hover,
        mut option_icon,
        closed_icon,
        mut option_label,
    } = opts;
    let display = if value.is_empty() {
        empty_text.to_string()
    } else {
        option_label
            .as_mut()
            .map(|f| f(value.as_str()))
            .unwrap_or_else(|| value.clone())
    };

    let orphan = (!value.is_empty() && !options.iter().any(|o| o == value)).then(|| value.clone());

    let closed_tex = closed_icon
        .then(|| {
            option_icon
                .as_mut()
                .filter(|_| !value.is_empty())
                .and_then(|cb| cb(ui.ctx(), value.as_str()))
        })
        .flatten();

    let mut changed = false;
    ui.horizontal(|ui| {
        // Must match `show_combo_ui` → `make_persistent_id(IdSalt::new(salt))`
        // on this horizontal child `ui` (its id differs from the caller's). A mismatch
        // re-requests search focus every frame, which flickers the Android soft keyboard.
        let button_id = ui.make_persistent_id(egui::IdSalt::new(&id_salt));
        let ids = ComboMenuIds {
            popup: button_id.with("popup"),
            search: button_id.with("search"),
            focused: button_id.with("search_focused"),
        };

        if let Some(tex) = closed_tex.as_ref() {
            crate::widgets::image_view::paint_process_icon(
                ui,
                tex,
                crate::widgets::image_view::PROCESS_ICON_SIDE,
            );
        }
        let mut ir = show_combo_ui(
            ui,
            &id_salt,
            display.clone(),
            ComboUiOpts {
                width,
                height: Some(searchable_combo_popup_height(ui.ctx())),
                truncate: true,
                close_behavior: egui::PopupCloseBehavior::CloseOnClickOutside,
            },
            |ui| {
                changed = paint_searchable_combo_menu(
                    ui,
                    value,
                    ids,
                    ComboEntries {
                        options,
                        none_label,
                        orphan: orphan.as_deref(),
                    },
                    &mut option_icon,
                    &mut option_label,
                    &mut on_option_hover,
                );
            },
        );

        if !egui::Popup::is_id_open(ui.ctx(), ids.popup) {
            clear_combo_query(ui.ctx(), ids);
        }

        if !value.is_empty() {
            if let Some(cb) = on_option_hover.as_mut() {
                cb(ui, &ir.response, value.as_str());
            }
        }

        ir.response = text_hover_if(
            ir.response.clone(),
            &display,
            combo_text_elided(ui, &ir.response, &display),
        );
        if changed {
            ir.response.mark_changed();
        }
        ir.response
    })
    .inner
}

/// Searchable option list opened from an existing button.
///
/// The button stays the closed face. Clicking it toggles this popup. Returns
/// whether `value` changed. `empty_text` and `closed_icon` apply only to
/// [`searchable_combo`]'s own closed button and are ignored here.
pub(crate) fn searchable_combo_popup(
    ui: &mut egui::Ui,
    button: &egui::Response,
    value: &mut String,
    opts: SearchableComboOpts<'_>,
) -> bool {
    let SearchableComboOpts {
        options,
        empty_text: _,
        none_label,
        width,
        mut on_option_hover,
        mut option_icon,
        closed_icon: _,
        mut option_label,
    } = opts;

    let orphan = (!value.is_empty() && !options.iter().any(|o| o == value)).then(|| value.clone());
    let popup_id = egui::Popup::default_response_id(button);
    let ids = ComboMenuIds {
        popup: popup_id,
        search: popup_id.with("search"),
        focused: popup_id.with("search_focused"),
    };
    let menu_width = width.unwrap_or_else(|| {
        searchable_popup_width(
            ui,
            options,
            orphan.as_deref(),
            none_label,
            &mut option_label,
            option_icon.is_some(),
        )
    });

    let mut changed = false;
    egui::Popup::menu(button)
        // `Popup::menu` installs menu chrome; combo popups keep the default frame.
        .style(egui::style::StyleModifier::default())
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(menu_width)
        .show(|ui| {
            changed = show_flush_combo_scroll(ui, searchable_combo_popup_height(ui.ctx()), |ui| {
                paint_searchable_combo_menu(
                    ui,
                    value,
                    ids,
                    ComboEntries {
                        options,
                        none_label,
                        orphan: orphan.as_deref(),
                    },
                    &mut option_icon,
                    &mut option_label,
                    &mut on_option_hover,
                )
            });
        });

    if !egui::Popup::is_id_open(ui.ctx(), popup_id) {
        clear_combo_query(ui.ctx(), ids);
    }
    changed
}

fn searchable_popup_width(
    ui: &egui::Ui,
    options: &[String],
    orphan: Option<&str>,
    none_label: Option<&str>,
    option_label: &mut Option<&mut ComboOptionLabel<'_>>,
    icons: bool,
) -> f32 {
    let mut widest = ui.spacing().combo_width;
    let mut consider = |text: &str| {
        widest = widest.max(crate::text::text_width(ui, text, egui::TextStyle::Button));
    };
    if let Some(label) = none_label {
        consider(label);
    }
    if let Some(custom) = orphan {
        consider(custom);
    }
    for opt in options {
        if let Some(label_of) = option_label.as_mut() {
            let label = label_of(opt.as_str());
            consider(&label);
        } else {
            consider(opt);
        }
    }
    let icon = if icons {
        crate::widgets::image_view::PROCESS_ICON_SIDE + ui.spacing().item_spacing.x
    } else {
        0.0
    };
    let pad = ui.spacing().button_padding.x * 2.0 + 8.0;
    let width = widest + icon + pad;
    let cap = (ui.ctx().content_rect().width() * 0.5).max(ui.spacing().combo_width);
    width.min(cap)
}

/// Ids of one searchable combo popup: the popup, its search box, and the
/// one-shot "search box focused" flag.
#[derive(Clone, Copy)]
struct ComboMenuIds {
    popup: egui::Id,
    search: egui::Id,
    focused: egui::Id,
}

/// Rows a searchable combo menu lists, before filtering.
#[derive(Clone, Copy)]
struct ComboEntries<'a> {
    options: &'a [String],
    /// `Some` offers an empty-string option with that label.
    none_label: Option<&'a str>,
    /// Current value missing from `options`, shown so it stays selectable.
    orphan: Option<&'a str>,
}

fn clear_combo_query(ctx: &egui::Context, ids: ComboMenuIds) {
    ctx.data_mut(|d| {
        d.remove::<String>(ids.search);
        d.remove::<bool>(ids.focused);
    });
}

fn paint_searchable_combo_menu(
    ui: &mut egui::Ui,
    value: &mut String,
    ids: ComboMenuIds,
    entries: ComboEntries<'_>,
    option_icon: &mut Option<&mut ComboOptionIcon<'_>>,
    option_label: &mut Option<&mut ComboOptionLabel<'_>>,
    on_option_hover: &mut Option<&mut ComboOptionHover<'_>>,
) -> bool {
    let ComboMenuIds {
        popup: popup_id,
        search: search_id,
        focused: focused_id,
    } = ids;
    let ComboEntries {
        options,
        none_label,
        orphan,
    } = entries;
    let mut search = ui
        .ctx()
        .data(|d| d.get_temp::<String>(search_id))
        .unwrap_or_default();
    // `desired_width(INFINITY)` fills the popup without advancing its
    // min_size — `available_width()` here ratchets the combo wider and
    // never shrinks back.
    let search_resp = ui.add(
        egui::TextEdit::singleline(&mut search)
            .id(search_id)
            .hint_text("Search…")
            .desired_width(f32::INFINITY),
    );
    let already_focused = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(focused_id))
        .unwrap_or(false);
    if !already_focused {
        search_resp.request_focus();
        ui.ctx().data_mut(|d| d.insert_temp(focused_id, true));
    }
    ui.ctx()
        .data_mut(|d| d.insert_temp(search_id, search.clone()));

    crate::layout::section_separator(ui);

    let q = search.trim().to_ascii_lowercase();
    let mut any = false;
    let mut changed = false;

    if let Some(label) = none_label {
        if q.is_empty() || fuzzy_match_fold(&q, label) {
            any = true;
            if ui.selectable_value(value, String::new(), label).clicked() {
                changed = true;
                egui::Popup::close_id(ui.ctx(), popup_id);
            }
        }
    }

    if let Some(custom) = orphan {
        if q.is_empty() || fuzzy_match_fold(&q, custom) {
            any = true;
            let resp = paint_combo_option(ui, value, custom, custom, option_icon);
            if let Some(cb) = on_option_hover.as_mut() {
                cb(ui, &resp, custom);
            }
            if resp.clicked() {
                changed = true;
                egui::Popup::close_id(ui.ctx(), popup_id);
            }
        }
    }

    for opt in options {
        if !q.is_empty() && !fuzzy_match_fold(&q, opt) {
            continue;
        }
        any = true;
        let label = option_label
            .as_mut()
            .map(|f| f(opt.as_str()))
            .unwrap_or_else(|| opt.clone());
        let resp = paint_combo_option(ui, value, opt.as_str(), &label, option_icon);
        if let Some(cb) = on_option_hover.as_mut() {
            cb(ui, &resp, opt.as_str());
        }
        if resp.clicked() {
            changed = true;
            egui::Popup::close_id(ui.ctx(), popup_id);
        }
    }

    if !any {
        // Combo-inline: title only (full list_vacancy chrome is too tall in popups).
        let copy = crate::widgets::list_vacancy_copy(&q, "options");
        ui.weak(copy.title);
    }
    changed
}

#[expect(
    clippy::disallowed_methods,
    reason = "list row in a dropdown / suggestion popup, not a button (out of widgets::Button scope)"
)]
fn paint_combo_option(
    ui: &mut egui::Ui,
    value: &mut String,
    option_value: &str,
    label: &str,
    option_icon: &mut Option<&mut ComboOptionIcon<'_>>,
) -> egui::Response {
    let selected = value.as_str() == option_value;
    let icon = option_icon
        .as_mut()
        .and_then(|cb| cb(ui.ctx(), option_value));
    let resp = ui
        .horizontal(|ui| {
            if let Some(tex) = icon.as_ref() {
                crate::widgets::image_view::paint_process_icon(
                    ui,
                    tex,
                    crate::widgets::image_view::PROCESS_ICON_SIDE,
                );
            }
            ui.selectable_label(selected, label)
        })
        .inner;
    if resp.clicked() {
        *value = option_value.to_string();
    }
    resp
}
