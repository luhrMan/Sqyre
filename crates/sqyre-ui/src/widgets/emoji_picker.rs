//! The button of a name's field that puts an emoji where the text cursor is
//! (`fields.md`).

use sqyre_domain::OwnSort;
use sqyre_theme::{Size, Theme};

use super::combo::{keep_width, searched_sections, sort_sections, Searched, NO_OPTIONS};
use super::icon::{glyph, ActionIconSpec};
use super::icon_grid;
use super::temp::{set_temp_state, temp_state};
use super::text_edit::{picked_into, selection_or_end};
use crate::emoji::{self, Emoji};
use crate::surface;

/// What the emoji button of a name's field did this frame.
#[derive(Clone, Copy)]
pub(crate) struct EmojiButton {
    /// It, or its popup, is being used, so the field is not left.
    pub(crate) in_use: bool,
    /// The keyboard went from it to something else.
    pub(crate) left: bool,
}

/// The button after `editor`, the one-line field of a `name`, whose popup
/// puts an emoji in place of what is selected there. The field has the
/// keyboard again once the popup closes.
pub(crate) fn emoji_button(
    ui: &mut egui::Ui,
    theme: &Theme,
    editor: &mut egui::Response,
    name: &mut String,
) -> EmojiButton {
    const LABEL: &str = "Add an emoji";
    let icon = ActionIconSpec::Glyph(glyph::SMILEY);
    let kind = super::ButtonKind::Neutral;
    let button = super::icon_button_tipped(ui, &icon, LABEL, kind, theme, true, LABEL);
    let id = editor.id.with("emoji");
    let mut picked = None;
    let open = surface::Surface::menu(id, &button).show(ui, |ui| {
        picked = emoji_grid(ui, theme, id);
        if picked.is_some() {
            surface::close_popups(ui.ctx());
        }
    });
    if let Some(emoji) = picked {
        let at = selection_or_end(ui.ctx(), editor.id, name);
        let end = at.start + emoji.text.len();
        name.replace_range(at, emoji.text);
        picked_into(editor, name, end);
    }
    let was_open = id.with("open");
    let closed = temp_state::<bool>(ui.ctx(), was_open) && !open;
    set_temp_state(ui.ctx(), was_open, open);
    if closed {
        editor.request_focus();
    }
    let pressed = button.is_pointer_button_down_on() || button.clicked();
    EmojiButton {
        in_use: open || closed || pressed || button.has_focus(),
        left: button.lost_focus(),
    }
}

/// Every emoji in a grid under a search, by Unicode's groups. Returns the
/// one picked.
fn emoji_grid(ui: &mut egui::Ui, theme: &Theme, id: egui::Id) -> Option<&'static Emoji> {
    keep_width(ui, ui.spacing().tooltip_width);
    let of = Searched {
        id,
        list: "emojis",
        empty: Some(NO_OPTIONS),
        add: None,
    };
    let gap = ui.spacing().item_spacing.x;
    let columns = icon_grid::columns(ui.available_width(), cell_side(ui), gap);
    let title = |emoji: &&Emoji| emoji.group;
    searched_sections(ui, theme, &of, found, title, columns, |ui, emoji| {
        emoji_cell(ui, emoji)
    })
}

/// The emojis whose name has every word of `query`, in Unicode's order or,
/// within each group, by name.
fn found(query: &str, sort: OwnSort) -> Vec<&'static Emoji> {
    let named = |emoji: &&Emoji| {
        let mut words = query.split_whitespace();
        words.all(|word| crate::text_matches(word, emoji.name))
    };
    let mut found: Vec<_> = emoji::all().iter().filter(named).collect();
    sort_sections(&mut found, sort, |emoji| emoji.group, |emoji| emoji.name);
    found
}

fn cell_side(ui: &egui::Ui) -> f32 {
    ui.spacing().interact_size.y
}

fn emoji_cell(ui: &mut egui::Ui, emoji: &Emoji) -> egui::Response {
    let padding = ui.spacing().button_padding;
    let (cell, at) = super::button::button_chrome(ui, Size::Icon, padding, true, false);
    super::labeled(&cell, egui::Role::Button, true, emoji.name);
    // Drawing one for the first time is slow, and most are out of sight.
    if ui.is_rect_visible(cell.rect) {
        let icon = ActionIconSpec::Emoji(emoji.text.to_owned());
        super::icon::paint(ui.painter(), at, &icon, ui.visuals().text_color());
        surface::tip(ui, &cell, emoji.name);
    }
    cell
}
