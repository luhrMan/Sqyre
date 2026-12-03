//! Shared egui widgets for `sqyre-app`, `sqyre-overlay`, and Android.
//!
//! Portable core below both apps (crate arrow `app`/`overlay` -> `sqyre-widgets`).
//! No app or overlay types. See `docs/examples/ui/`.

pub mod focus_nav;

/// Right-anchored button strip that only claims its height.
///
/// `with_layout(right_to_left)` would report the whole offered width as
/// `min_size`, stretching auto-sized dialogs; painting into a floating child
/// anchors buttons to the right edge while the row stays as wide as content.
pub fn right_button_row(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    // Clip is paint bound, `max_rect` layout bound.
    let right = ui.max_rect().right().min(ui.clip_rect().right());
    let h = ui.spacing().interact_size.y;
    let top = ui.cursor().min.y;
    let strip = egui::Rect::from_min_max(
        ui.cursor().min,
        egui::pos2(right.max(ui.cursor().min.x + 1.0), top + h),
    );
    let mut row = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(strip)
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    add(&mut row);
    ui.add_space(h);
}

/// Plain menu entry.
pub fn menu_item(ui: &mut egui::Ui, label: &str, enabled: bool) -> bool {
    ui.add_enabled(enabled, egui::Button::new(label)).clicked()
}

/// Outcome of a confirm + cancel row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmCancel {
    None,
    Confirm,
    Cancel,
}

/// Visual role for a confirm-choice button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmKind {
    /// Neutral primary (Overwrite, Yes, Add, …).
    Primary,
    /// Destructive primary (Delete, …).
    Destructive,
}

/// Outcome of a multi-choice confirm row (Cancel + labeled choices).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmChoice {
    None,
    Cancel,
    /// Index into the choices slice.
    Choice(usize),
}

/// Consume Esc only when `ui` is in the top window / popup (or a tooltip), so one
/// press closes one surface instead of whichever window painted first.
pub fn consume_escape(ui: &mut egui::Ui) -> bool {
    focus_nav::is_top_layer(ui.ctx(), ui.layer_id())
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
}

/// Esc → cancel; Enter → confirm for top-level confirm popups. Keys are
/// consumed so they do not leak. Enter only when confirm is top window and no
/// focused widget inside it owns the key.
pub fn poll_confirm_keys(ui: &mut egui::Ui) -> ConfirmCancel {
    if consume_escape(ui) {
        ConfirmCancel::Cancel
    } else if focus_nav::is_top_layer(ui.ctx(), ui.layer_id())
        && !focus_nav::focused_in_layer(ui.ctx(), ui.layer_id())
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
    {
        ConfirmCancel::Confirm
    } else {
        ConfirmCancel::None
    }
}
