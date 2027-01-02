//! OS-neutral model for a button's right-click context menu, which native
//! hosts paint at the cursor.
//!
//! The model owns rows, hover/pressed state, and the press → release → pick,
//! outside-press, and Esc rules. Hosts only create, paint, and destroy the
//! window and feed it pointer samples.

use crate::context_menu::{
    action_from_context_pick, context_menu_row_names, OverlayButtonContextAction,
};
use crate::host_common::OverlayButtonSpec;
use crate::raster::{rasterize_menu, MenuRow};
use sqyre_ports::DesktopRect;
use sqyre_theme::Color;

/// What the host should do after feeding the menu an input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuEvent {
    None,
    Repaint,
    /// The menu is done, with the picked action or `None` when cancelled.
    Close(Option<OverlayButtonContextAction>),
}

pub struct PopupMenu {
    pub button_id: String,
    pub title: String,
    pub names: Vec<String>,
    /// `(name, x, y, w, h)` relative to the panel. Empty name = Cancel.
    pub rows: Vec<MenuRow>,
    /// Desktop top-left after on-screen placement.
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub hover: Option<usize>,
    pub pressed: Option<usize>,
    /// What its borders are drawn in.
    accent: Color,
    /// Previous left sample for outside-press dismiss. Starts held so the
    /// press that opened the menu is not an outside press.
    last_btn1: bool,
    last_escape: bool,
}

impl PopupMenu {
    /// Rasterize `button`'s panel, titled by its tip, and place it near `(anchor_x, anchor_y)` on that
    /// monitor. Returns the menu and its first frame (RGBA), or `None` when
    /// there is nothing to paint.
    pub fn open(
        button: &OverlayButtonSpec,
        (anchor_x, anchor_y): (i32, i32),
        monitors: &[DesktopRect],
    ) -> Option<(Self, Vec<u8>)> {
        let title = match button.tip.trim() {
            "" => button.id.clone(),
            tip => tip.to_string(),
        };
        let accent = button.accent;
        let names = context_menu_row_names();
        let (w, h, rgba, rows) = rasterize_menu(&title, &names, None, None, accent);
        if w == 0 || h == 0 || rgba.is_empty() || rows.is_empty() {
            return None;
        }
        let (x, y) =
            crate::os_popup::place_cursor_popup(anchor_x, anchor_y, w as i32, h as i32, monitors);
        let menu = Self {
            button_id: button.id.clone(),
            title,
            names,
            rows,
            x,
            y,
            w,
            h,
            hover: None,
            pressed: None,
            accent,
            last_btn1: true,
            last_escape: false,
        };
        Some((menu, rgba))
    }

    /// Re-rasterize with the current hover / pressed rows.
    pub fn paint(&mut self) -> Option<Vec<u8>> {
        let (w, h, rgba, rows) = rasterize_menu(
            &self.title,
            &self.names,
            self.hover,
            self.pressed,
            self.accent,
        );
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
        crate::menu_hit::menu_row_at(&self.rows, lx, ly)
    }

    /// Desktop point inside the panel.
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
            MenuEvent::Close(None)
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
    /// panel cancels, reported as `true`. Covers lost grabs and games that eat
    /// mouse messages.
    pub fn outside_press(&mut self, btn1: bool, pos: Option<(i32, i32)>) -> bool {
        let (x, y, w, h) = (self.x, self.y, self.w as i32, self.h as i32);
        crate::hub_dismiss::outside_press(btn1, pos, &mut self.last_btn1, |px, py| {
            crate::os_popup::point_in_popup(px, py, x, y, w, h)
        })
        .is_some()
    }

    /// Polled Esc key: a new press cancels, reported as `true`.
    pub fn escape(&mut self, down: bool) -> bool {
        crate::hub_dismiss::rising_edge(down, &mut self.last_escape)
    }

    /// The action on `row`; `None` for Cancel.
    fn pick(&self, row: usize) -> Option<OverlayButtonContextAction> {
        let (name, ..) = self.rows.get(row)?;
        action_from_context_pick(&self.button_id, name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu() -> PopupMenu {
        let button = OverlayButtonSpec {
            id: "b".into(),
            tip: "Title".into(),
            ..crate::host_common::tests::spec()
        };
        PopupMenu::open(&button, (100, 100), &[]).expect("menu").0
    }

    /// The menu is titled by the button's tip, or its id when it has none,
    /// and stays in the button's colour when painted again.
    #[test]
    fn a_menu_takes_its_title_and_colour_from_its_button() {
        assert_eq!(menu().title, "Title");
        let painted = |accent| {
            let button = OverlayButtonSpec {
                id: "b".into(),
                tip: " ".into(),
                accent,
                ..crate::host_common::tests::spec()
            };
            let (mut menu, first) = PopupMenu::open(&button, (100, 100), &[]).expect("menu");
            assert_eq!(menu.title, "b");
            assert_eq!(menu.paint().as_ref(), Some(&first), "nothing changed");
            menu.pressed = Some(0);
            menu.paint().expect("a frame")
        };
        let blue = Color::rgb(40, 90, 230);
        let has_blue = |frame: &[u8]| frame.as_chunks::<4>().0.contains(&blue.to_rgba());
        assert!(has_blue(&painted(blue)));
        assert!(!has_blue(&painted(sqyre_theme::BRAND_GOLD)));
    }

    fn centre(m: &PopupMenu, row: usize) -> (i32, i32) {
        let (_, x, y, w, h) = &m.rows[row];
        (x + *w as i32 / 2, y + *h as i32 / 2)
    }

    #[test]
    fn releasing_on_another_row_does_not_pick() {
        let mut m = menu();
        let (x0, y0) = centre(&m, 0);
        let (x1, y1) = centre(&m, 1);
        m.press_local(x0, y0);
        assert_eq!(m.release_local(x1, y1), MenuEvent::Repaint);
        assert_eq!(m.pressed, None);
    }

    #[test]
    fn the_cancel_row_and_outside_presses_dismiss() {
        let mut m = menu();
        let cancel = m.rows.len() - 1;
        assert!(m.rows[cancel].0.is_empty(), "last row is Cancel");
        let (x, y) = centre(&m, cancel);
        m.press_local(x, y);
        assert_eq!(m.release_local(x, y), MenuEvent::Close(None));
        assert_eq!(m.press_local(-5, 3), MenuEvent::Close(None));
        assert_eq!(m.press_local(2, 2), MenuEvent::None, "title press");
    }

    #[test]
    fn a_polled_press_outside_the_panel_dismisses_once_the_opening_press_lifts() {
        let mut m = menu();
        let far = Some((m.x + m.w as i32 + 50, m.y));
        assert!(m.contains(m.x + 1, m.y + 1));
        assert!(!m.contains(m.x + m.w as i32 + 50, m.y));
        assert!(!m.outside_press(true, far), "opening press still held");
        assert!(!m.outside_press(false, far));
        assert!(!m.outside_press(true, Some((m.x + 1, m.y + 1))), "inside");
        m.outside_press(false, far);
        assert!(m.outside_press(true, far));
    }

    #[test]
    fn context_picks_map_to_actions_and_esc_cancels() {
        let mut m = menu();
        let (x, y) = centre(&m, 1);
        m.press_local(x, y);
        assert_eq!(
            m.release_local(x, y),
            MenuEvent::Close(Some(OverlayButtonContextAction::Disable {
                button_id: "b".into()
            }))
        );
        assert!(m.escape(true));
        assert!(!m.escape(true), "held");
    }

    #[test]
    fn hover_repaints_only_on_change() {
        let mut m = menu();
        let (x, y) = centre(&m, 0);
        assert_eq!(m.hover_local(Some((x, y))), MenuEvent::Repaint);
        assert_eq!(m.hover_local(Some((x, y))), MenuEvent::None);
        assert_eq!(m.hover_local(None), MenuEvent::Repaint);
    }
}
