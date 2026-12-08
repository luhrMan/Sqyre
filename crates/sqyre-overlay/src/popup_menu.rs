//! OS-neutral model for the near-cursor menus native hosts paint: the hotkey
//! chooser and a button's right-click context menu.
//!
//! The model owns rows, hover/pressed state, and the press → release → pick,
//! outside-press, and Esc rules. Hosts only create, paint, and destroy the
//! window and feed it pointer samples.

use crate::context_menu::{action_from_context_pick, OverlayButtonContextAction};
use crate::host_common::HotkeyChooserResult;
use crate::raster::{rasterize_chooser, ChooserRow};

/// What the menu is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MenuPurpose {
    /// Hotkey conflict chooser: picks go to the app's chooser slot.
    #[cfg_attr(
        all(target_os = "windows", not(test)),
        expect(dead_code, reason = "the Win32 host has no hotkey chooser yet")
    )]
    Chooser,
    /// Right-click menu for one overlay button.
    Context { button_id: String },
}

/// Outcome of a closed menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MenuResult {
    Chooser(HotkeyChooserResult),
    /// `None` when the menu was cancelled.
    Context(Option<OverlayButtonContextAction>),
}

/// What the host should do after feeding the menu an input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MenuEvent {
    None,
    Repaint,
    Close(MenuResult),
}

pub(crate) struct PopupMenu {
    pub purpose: MenuPurpose,
    pub title: String,
    pub names: Vec<String>,
    /// `(name, x, y, w, h)` relative to the panel. Empty name = Cancel.
    pub rows: Vec<ChooserRow>,
    /// Desktop top-left after on-screen placement.
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub hover: Option<usize>,
    pub pressed: Option<usize>,
    /// Previous left sample for outside-press dismiss. Starts held so the
    /// press that opened the menu is not an outside press.
    last_btn1: bool,
    last_escape: bool,
}

impl PopupMenu {
    /// Rasterize the panel and place it near `(anchor_x, anchor_y)` on that
    /// monitor. Returns the menu and its first frame (RGBA), or `None` when
    /// there is nothing to paint.
    pub fn open(
        purpose: MenuPurpose,
        title: String,
        names: Vec<String>,
        anchor_x: i32,
        anchor_y: i32,
    ) -> Option<(Self, Vec<u8>)> {
        let (w, h, rgba, rows) = rasterize_chooser(&title, &names, None, None);
        if w == 0 || h == 0 || rgba.is_empty() || rows.is_empty() {
            return None;
        }
        let (x, y) = crate::os_popup::place_cursor_popup(anchor_x, anchor_y, w as i32, h as i32);
        let menu = Self {
            purpose,
            title,
            names,
            rows,
            x,
            y,
            w,
            h,
            hover: None,
            pressed: None,
            last_btn1: true,
            last_escape: false,
        };
        Some((menu, rgba))
    }

    /// Re-rasterize with the current hover / pressed rows.
    pub fn paint(&mut self) -> Option<Vec<u8>> {
        let (w, h, rgba, rows) =
            rasterize_chooser(&self.title, &self.names, self.hover, self.pressed);
        if w == 0 || h == 0 || rgba.is_empty() {
            return None;
        }
        self.rows = rows;
        self.w = w;
        self.h = h;
        Some(rgba)
    }

    /// Row under panel-local `(lx, ly)`.
    pub fn row_at(&self, lx: i32, ly: i32) -> Option<usize> {
        crate::chooser_hit::chooser_row_at(&self.rows, lx, ly)
    }

    /// Desktop point inside the panel.
    #[cfg_attr(
        all(target_os = "windows", not(test)),
        expect(dead_code, reason = "Win32 routes menu input by window, not position")
    )]
    pub fn contains(&self, x: i32, y: i32) -> bool {
        crate::os_popup::point_in_popup(x, y, self.x, self.y, self.w as i32, self.h as i32)
    }

    /// Pointer moved to panel-local `(lx, ly)`; `None` when it left the panel.
    pub fn hover_local(&mut self, local: Option<(i32, i32)>) -> MenuEvent {
        let hover = local.and_then(|(lx, ly)| self.row_at(lx, ly));
        if self.hover == hover {
            return MenuEvent::None;
        }
        self.hover = hover;
        MenuEvent::Repaint
    }

    /// Left press at panel-local `(lx, ly)`. A row arms; outside the panel
    /// cancels; the title does nothing.
    pub fn press_local(&mut self, lx: i32, ly: i32) -> MenuEvent {
        if let Some(row) = self.row_at(lx, ly) {
            self.pressed = Some(row);
            self.hover = Some(row);
            return MenuEvent::Repaint;
        }
        let outside = lx < 0 || ly < 0 || lx >= self.w as i32 || ly >= self.h as i32;
        if outside {
            MenuEvent::Close(self.dismissed())
        } else {
            MenuEvent::None
        }
    }

    /// Left release at panel-local `(lx, ly)`: picks the pressed row when the
    /// release lands on it.
    pub fn release_local(&mut self, lx: i32, ly: i32) -> MenuEvent {
        let Some(pressed) = self.pressed.take() else {
            return MenuEvent::None;
        };
        if self.row_at(lx, ly) == Some(pressed) {
            MenuEvent::Close(self.pick(pressed))
        } else {
            MenuEvent::Repaint
        }
    }

    /// Polled left button and desktop position: a new press outside the
    /// panel cancels (covers lost grabs and games that eat mouse messages).
    pub fn outside_press(&mut self, btn1: bool, pos: Option<(i32, i32)>) -> Option<MenuResult> {
        let (x, y, w, h) = (self.x, self.y, self.w as i32, self.h as i32);
        crate::hub_dismiss::outside_press(btn1, pos, &mut self.last_btn1, |px, py| {
            crate::os_popup::point_in_popup(px, py, x, y, w, h)
        })
        .map(|_| self.dismissed())
    }

    /// Polled Esc key: a new press cancels.
    #[cfg_attr(
        all(not(target_os = "windows"), not(test)),
        expect(dead_code, reason = "only the Win32 host polls the keyboard")
    )]
    pub fn escape(&mut self, down: bool) -> Option<MenuResult> {
        crate::hub_dismiss::rising_edge(down, &mut self.last_escape).then(|| self.dismissed())
    }

    /// Result of closing without a pick.
    pub fn dismissed(&self) -> MenuResult {
        match &self.purpose {
            MenuPurpose::Chooser => MenuResult::Chooser(HotkeyChooserResult::Dismissed),
            MenuPurpose::Context { .. } => MenuResult::Context(None),
        }
    }

    fn pick(&self, row: usize) -> MenuResult {
        let name = self.rows.get(row).map(|(n, ..)| n.as_str()).unwrap_or("");
        if name.is_empty() {
            return self.dismissed();
        }
        match &self.purpose {
            MenuPurpose::Chooser => MenuResult::Chooser(HotkeyChooserResult::Picked(name.into())),
            MenuPurpose::Context { button_id } => {
                MenuResult::Context(action_from_context_pick(button_id, name))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu(purpose: MenuPurpose) -> PopupMenu {
        let names = match purpose {
            MenuPurpose::Chooser => vec!["Alpha".to_string(), "Beta".to_string()],
            MenuPurpose::Context { .. } => crate::context_menu_row_names(),
        };
        PopupMenu::open(purpose, "Title".into(), names, 100, 100)
            .expect("menu")
            .0
    }

    fn centre(m: &PopupMenu, row: usize) -> (i32, i32) {
        let (_, x, y, w, h) = &m.rows[row];
        (x + *w as i32 / 2, y + *h as i32 / 2)
    }

    #[test]
    fn press_and_release_on_a_row_picks_it() {
        let mut m = menu(MenuPurpose::Chooser);
        let (x, y) = centre(&m, 1);
        assert_eq!(m.press_local(x, y), MenuEvent::Repaint);
        assert_eq!(
            m.release_local(x, y),
            MenuEvent::Close(MenuResult::Chooser(HotkeyChooserResult::Picked(
                "Beta".into()
            )))
        );
    }

    #[test]
    fn releasing_on_another_row_does_not_pick() {
        let mut m = menu(MenuPurpose::Chooser);
        let (x0, y0) = centre(&m, 0);
        let (x1, y1) = centre(&m, 1);
        m.press_local(x0, y0);
        assert_eq!(m.release_local(x1, y1), MenuEvent::Repaint);
        assert_eq!(m.pressed, None);
    }

    #[test]
    fn the_cancel_row_and_outside_presses_dismiss() {
        let mut m = menu(MenuPurpose::Chooser);
        let cancel = m.rows.len() - 1;
        assert!(m.rows[cancel].0.is_empty(), "last row is Cancel");
        let (x, y) = centre(&m, cancel);
        m.press_local(x, y);
        assert_eq!(
            m.release_local(x, y),
            MenuEvent::Close(MenuResult::Chooser(HotkeyChooserResult::Dismissed))
        );
        assert_eq!(
            m.press_local(-5, 3),
            MenuEvent::Close(MenuResult::Chooser(HotkeyChooserResult::Dismissed))
        );
        assert_eq!(m.press_local(2, 2), MenuEvent::None, "title press");
    }

    #[test]
    fn a_polled_press_outside_the_panel_dismisses_once_the_opening_press_lifts() {
        let mut m = menu(MenuPurpose::Context {
            button_id: "b".into(),
        });
        let far = Some((m.x + m.w as i32 + 50, m.y));
        assert!(m.contains(m.x + 1, m.y + 1));
        assert!(!m.contains(m.x + m.w as i32 + 50, m.y));
        assert_eq!(m.outside_press(true, far), None, "opening press still held");
        assert_eq!(m.outside_press(false, far), None);
        assert_eq!(
            m.outside_press(true, Some((m.x + 1, m.y + 1))),
            None,
            "inside"
        );
        m.outside_press(false, far);
        assert_eq!(m.outside_press(true, far), Some(MenuResult::Context(None)));
    }

    #[test]
    fn context_picks_map_to_actions_and_esc_cancels() {
        let mut m = menu(MenuPurpose::Context {
            button_id: "b".into(),
        });
        let (x, y) = centre(&m, 1);
        m.press_local(x, y);
        assert_eq!(
            m.release_local(x, y),
            MenuEvent::Close(MenuResult::Context(Some(
                OverlayButtonContextAction::Disable {
                    button_id: "b".into()
                }
            )))
        );
        assert_eq!(m.escape(true), Some(MenuResult::Context(None)));
        assert_eq!(m.escape(true), None, "held");
    }

    #[test]
    fn hover_repaints_only_on_change() {
        let mut m = menu(MenuPurpose::Chooser);
        let (x, y) = centre(&m, 0);
        assert_eq!(m.hover_local(Some((x, y))), MenuEvent::Repaint);
        assert_eq!(m.hover_local(Some((x, y))), MenuEvent::None);
        assert_eq!(m.hover_local(None), MenuEvent::Repaint);
    }
}
