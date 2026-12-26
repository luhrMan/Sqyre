//! Choice and reference pickers: a button naming the current value
//! opening the Popup surface's menu of choices. Option lists come
//! from the enum's `ALL` table or the app's reference options, never
//! from call-site literals.

use crate::surface;
use crate::view::RefOption;
use crate::widgets::icon::texture_icon;
use crate::widgets::texture::TextureStore;

/// One choice in a combo/picker menu.
#[derive(Clone, Copy, Debug)]
pub struct Choice {
    /// The wire word written back when picked.
    pub wire: &'static str,
    /// The label shown in the menu and on the closed button.
    pub label: &'static str,
}

/// A choice button showing `current_label` opening its menu.
/// Returns the picked choice's wire word, if one was picked.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
pub(crate) fn combo(
    ui: &mut egui::Ui,
    label: &str,
    current_label: &str,
    choices: &[Choice],
) -> Option<&'static str> {
    let response = ui.add(
        egui::Button::new(picker_button_text(current_label))
            .min_size(egui::vec2(crate::layout::fill_width(ui), 0.0)),
    );
    super::labeled(&response, egui::Role::ComboBox, true, label);
    let id = ui.make_persistent_id(("sqyre-combo", label));
    let mut picked = None;
    surface::Surface::menu(id, &response).show(ui, |ui| {
        for choice in choices {
            let row = ui.add(egui::Button::new(choice.label));
            if row.clicked() {
                picked = Some(choice.wire);
                surface::close_popups(ui.ctx());
            }
        }
    });
    picked
}

/// The picker as a bare trailing icon slot beside a text editor:
/// a magnifier button (named `label`, its hover tip) opening the
/// options menu — the value itself stays in the editor. Returns the
/// picked wire text.
pub(crate) fn picker_slot(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    theme: &sqyre_theme::Theme,
    label: &str,
    options: &[RefOption],
) -> PickerSlot {
    let anchor = super::icon_response(ui, super::icon::glyph::MAGNIFYING_GLASS.into(), label);
    let id = ui.make_persistent_id(("sqyre-picker-slot", label));
    let mut picked = None;
    let mut hovered: Option<String> = None;
    surface::Surface::menu(id, &anchor).show(ui, |ui| {
        for option in options {
            if option_row(ui, textures, theme, option, &mut picked).hovered() {
                hovered = Some(option.wire.clone());
            }
        }
    });
    // Another frame when it moved on, for what the app shows about it.
    if super::temp::temp_state::<Option<String>>(ui.ctx(), id) != hovered {
        super::temp::set_temp_state(ui.ctx(), id, hovered.clone());
        ui.ctx().request_repaint();
    }
    PickerSlot { picked, hovered }
}

/// What a [`picker_slot`] did this frame, as options' wire texts.
pub(crate) struct PickerSlot {
    pub picked: Option<String>,
    /// The option under the pointer.
    pub hovered: Option<String>,
}

/// One picker-menu row: the saved icon beside the
/// option's label when the option carries one, then the choice
/// button itself.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
fn option_row(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    theme: &sqyre_theme::Theme,
    option: &RefOption,
    picked: &mut Option<String>,
) -> egui::Response {
    crate::layout::centred_row(ui, |ui| {
        if let Some(tex) = option
            .saved_icon
            .as_deref()
            .and_then(|bytes| textures.saved_icon(ui.ctx(), bytes))
        {
            texture_icon(ui, tex);
        }
        let row = ui.add(egui::Button::new(option.label.clone()));
        super::icon_grid::image_tip(
            ui,
            textures,
            theme,
            &row,
            None,
            &option.images,
            option.image_kind,
        );
        if row.clicked() {
            *picked = Some(option.wire.clone());
            surface::close_popups(ui.ctx());
        }
        row
    })
}

/// The text a choice or picker button shows for `current`.
fn picker_button_text(current: &str) -> String {
    if current.is_empty() {
        "Not set".to_string()
    } else {
        current.to_string()
    }
}

/// A reference picker entry: a button naming the current reference
/// (or "Not set") opening its options. Returns the picked wire text.
pub(crate) fn picker(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    theme: &sqyre_theme::Theme,
    label: &str,
    current: &str,
    options: &[RefOption],
) -> Option<String> {
    picker_sized(ui, textures, theme, label, current, options, true)
}

/// [`picker`] frameless, for a picker inside a bordered pair
/// (a key field's record pair): the pair's frame owns the
/// stroke, so the button paints none of its own.
pub(crate) fn picker_frameless(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    theme: &sqyre_theme::Theme,
    label: &str,
    current: &str,
    options: &[RefOption],
) -> Option<String> {
    picker_sized(ui, textures, theme, label, current, options, false)
}

/// [`picker`] of several: its options are an icon grid that stays open,
/// those `selected` lit. Returns the option clicked, to add or remove.
pub(crate) fn grid_picker<'o>(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    theme: &sqyre_theme::Theme,
    label: &str,
    options: &'o [RefOption],
    selected: impl Fn(&RefOption) -> bool,
) -> Option<&'o RefOption> {
    let mut picked = None;
    picker_menu(ui, label, "Pick\u{2026}", true, |ui| {
        ui.set_max_width(ui.spacing().tooltip_width);
        picked = super::icon_grid::option_grid(ui, textures, theme, options, selected);
    });
    picked
}

fn picker_sized(
    ui: &mut egui::Ui,
    textures: &mut TextureStore,
    theme: &sqyre_theme::Theme,
    label: &str,
    current: &str,
    options: &[RefOption],
    framed: bool,
) -> Option<String> {
    let mut picked = None;
    picker_menu(ui, label, current, framed, |ui| {
        for option in options {
            option_row(ui, textures, theme, option, &mut picked);
        }
    });
    picked
}

/// A picker's button showing `current`, and the menu it opens.
#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
fn picker_menu(
    ui: &mut egui::Ui,
    label: &str,
    current: &str,
    framed: bool,
    contents: impl FnOnce(&mut egui::Ui),
) {
    let response = ui.add(
        egui::Button::new(picker_button_text(current))
            .frame(framed)
            .min_size(egui::vec2(crate::layout::fill_width(ui), 0.0)),
    );
    super::labeled(&response, egui::Role::ComboBox, true, label);
    let id = ui.make_persistent_id(("sqyre-picker", label));
    surface::Surface::menu(id, &response).show(ui, contents);
}

/// An unfinished `{…` token at the end of `value`: its `{` byte
/// index and the query typed after it. `{` after `$`, and `{{`,
/// open nothing (`fields.md`).
fn unfinished_brace_token(value: &str) -> Option<(usize, String)> {
    let start = value.rfind('{')?;
    if start > 0 {
        let prev = value[..start].chars().next_back()?;
        if prev == '$' || prev == '{' {
            return None;
        }
    }
    let query = &value[start + 1..];
    if query.contains(['}', '{', '\n']) {
        return None;
    }
    Some((start, query.to_string()))
}

/// An unfinished `@…` token at the end of `value`: its `@` byte
/// index and the query typed after it. An `@` mid-word (after a
/// letter, digit or `_`, as in an email address) opens nothing.
fn unfinished_at_token(value: &str) -> Option<(usize, String)> {
    let start = value.rfind('@')?;
    if start > 0 {
        let prev = value[..start].chars().next_back()?;
        if prev.is_alphanumeric() || prev == '_' {
            return None;
        }
    }
    let query = &value[start + 1..];
    if query.contains('\n') {
        return None;
    }
    Some((start, query.to_string()))
}

/// Suggestions for an unfinished token: the known names matching
/// the query as every list filter matches (`lists.md`).
fn token_suggestions(known: &[String], query: &str) -> Vec<String> {
    known
        .iter()
        .filter(|name| crate::name_matches(query, name))
        .cloned()
        .collect()
}

/// The tag typed into a tag filter, after its sign: its byte index and
/// the text. A tag that is already one of `known` needs no completing.
fn unfinished_tag(value: &str, known: &[String]) -> Option<(usize, String)> {
    let tag = value
        .trim_start()
        .trim_start_matches(['+', '-'])
        .trim_start();
    let is = |name: &String| sqyre_domain::TagName::new(name) == sqyre_domain::TagName::new(tag);
    if tag.is_empty() || known.iter().any(is) {
        return None;
    }
    Some((value.len() - tag.len(), tag.to_string()))
}

/// Completion of a tag filter under its entry box (`fields.md`): the
/// known tags matching what is typed after the sign. See
/// [`var_completion_menu`].
pub(crate) fn tag_completion_menu(
    ui: &mut egui::Ui,
    anchor: &egui::Response,
    value: &mut String,
    known: &[String],
) -> Completion {
    let token = unfinished_tag(value, known);
    completion_menu(ui, anchor, value, token, known, "tag-completion", |tag| {
        tag.to_string()
    })
}

/// What a completion menu did this frame.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Completion {
    /// A name was picked, which changed the value.
    pub picked: bool,
    /// The pointer is on the menu, so a press there leaves the editor
    /// only to pick.
    pub hovered: bool,
}

/// `{variable}` completion under an editor (`fields.md`): while
/// the value ends in an unfinished `{…`, its matching known
/// names hang below the editor as a menu; picking one replaces
/// just that token.
pub(crate) fn var_completion_menu(
    ui: &mut egui::Ui,
    anchor: &egui::Response,
    value: &mut String,
    known: &[String],
) -> Completion {
    completion_menu(
        ui,
        anchor,
        value,
        unfinished_brace_token(value),
        known,
        "var-completion",
        |name| format!("{{{name}}}"),
    )
}

/// `@` completion under a builder editor (`fields.md`: the AI
/// and YAML builders complete `@` the same way): while the value
/// ends in an unfinished `@…`, its matching known names hang
/// below the editor; picking one replaces just that token with
/// `@name`.
pub(crate) fn at_completion_menu(
    ui: &mut egui::Ui,
    anchor: &egui::Response,
    value: &mut String,
    known: &[String],
) -> Completion {
    completion_menu(
        ui,
        anchor,
        value,
        unfinished_at_token(value),
        known,
        "at-completion",
        |name| format!("@{name}"),
    )
}

#[expect(
    clippy::disallowed_methods,
    reason = "leaf controls are private to widgets/ (a permitted site)"
)]
fn completion_menu(
    ui: &mut egui::Ui,
    anchor: &egui::Response,
    value: &mut String,
    token: Option<(usize, String)>,
    known: &[String],
    id_tag: &str,
    wrap: impl Fn(&str) -> String,
) -> Completion {
    let Some((start, query)) = token else {
        return Completion::default();
    };
    let suggestions = token_suggestions(known, &query);
    if suggestions.is_empty() {
        return Completion::default();
    }
    let id = ui.make_persistent_id((id_tag, anchor.id));
    // ↑/↓ move the highlighted suggestion, wrapping (lists.md);
    // Enter picks it. The editor keeps its focus either way —
    // the keys are taken here, above its caret's own handling.
    let mut selected: usize = super::temp::temp_state(ui.ctx(), id.with("selected"));
    if selected >= suggestions.len() {
        selected = suggestions.len() - 1;
    }
    let step = super::list::take_arrow(ui);
    if let Some(next) =
        step.and_then(|s| super::list::stepped(Some(selected), s, suggestions.len()))
    {
        selected = next;
        super::temp::set_temp_state(ui.ctx(), id.with("selected"), selected);
    }
    let mut picked: Option<String> = None;
    if ui.input_mut(|i| crate::view::take_key(&mut i.events, egui::Key::Enter)) {
        picked = Some(suggestions[selected].clone());
        surface::close_popups(ui.ctx());
    }
    let mut hovered = false;
    surface::Surface::context_menu(id, egui::PopupAnchor::ParentRect(anchor.rect), true).show(
        ui,
        |ui| {
            hovered = ui.ui_contains_pointer();
            for (index, name) in suggestions.iter().enumerate() {
                let row = ui.add(egui::Button::new(name.clone()).selected(index == selected));
                if row.clicked() {
                    picked = Some(name.clone());
                    surface::close_popups(ui.ctx());
                }
            }
        },
    );
    let Some(name) = picked else {
        return Completion {
            picked: false,
            hovered,
        };
    };
    let prefix = value[..start].to_string();
    *value = format!("{}{}", prefix, wrap(&name));
    Completion {
        picked: true,
        hovered,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unfinished_tokens_open_and_close_by_the_rules() {
        assert_eq!(
            unfinished_brace_token("say {sco"),
            Some((4, "sco".to_string())),
        );
        assert_eq!(
            unfinished_brace_token("pay ${x"),
            None,
            "a brace after a dollar opens nothing"
        );
        assert_eq!(
            unfinished_brace_token("{{x"),
            None,
            "a double brace opens nothing"
        );
        assert_eq!(
            unfinished_brace_token("done {x}"),
            None,
            "a closed token opens nothing"
        );
        let tags = ["Rare".to_string()];
        assert_eq!(unfinished_tag("-ra", &tags), Some((1, "ra".to_string())));
        assert_eq!(
            unfinished_tag("+rare", &tags),
            None,
            "a whole tag is finished"
        );
        assert_eq!(unfinished_tag("-", &tags), None, "no tag is typed yet");
        assert_eq!(
            unfinished_at_token("ask @sco"),
            Some((4, "sco".to_string())),
        );
        assert_eq!(
            unfinished_at_token("mail me@example"),
            None,
            "a mid-word `@` opens nothing"
        );
    }
}
