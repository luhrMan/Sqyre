//! The left bar's icons and the submenus that open from them (`layout.md`).

use std::sync::Arc;

use super::{RowCount, ShowCx};
use crate::intent::Intent;
use crate::widgets::count::CountBubble;
use crate::widgets::icon::{glyph, ActionIconSpec};
use crate::widgets::list::{self, GroupedMenu};
use crate::widgets::temp::{set_temp_state, temp_state};
use crate::widgets::{toggle_response, ButtonKind, RowIcon};
use crate::{ProblemMark, RowOutcome};

/// A submenu of the left bar. One is open at a time.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Submenu {
    /// The page's whole list, under its search.
    List,
    /// The group of the macro list with this key.
    Group(String),
    /// The macros to start from.
    Templates,
}

/// What an icon of the left bar shows, and what its tooltip and problem mark
/// say.
pub struct BarIcon<'a> {
    /// The saved icons of what it stands for, the first of which shows.
    pub saved: &'a [Arc<[u8]>],
    /// What shows when there is none.
    pub stand_in: ActionIconSpec,
    pub label: &'a str,
    pub count: Option<usize>,
    pub selected: bool,
    pub problem: Option<&'a ProblemMark>,
}

/// Whether the pointer passing over an icon opened the submenu that is open:
/// the click that follows leaves it open.
fn passed_id() -> egui::Id {
    egui::Id::unique("submenu-passed")
}

impl ShowCx<'_> {
    fn bar_icon(&mut self, icon: &BarIcon<'_>) -> egui::Response {
        self.marked_row(icon.problem, |cx| {
            let (ui, rest) = cx.split();
            let first = icon.saved.first();
            let saved = first.and_then(|bytes| rest.textures.saved_icon(ui.ctx(), bytes));
            let lead = list::bar_lead(saved.as_slice(), &icon.stand_in);
            let count = icon
                .count
                .map(|count| CountBubble::new(ui, rest.theme, count));
            list::panel_row(ui, icon.label, icon.selected, Some(lead), count)
        })
    }

    /// The icon of a macro, with its row `menu` (`lists.md`).
    pub fn bar_macro(&mut self, icon: &BarIcon<'_>, menu: &GroupedMenu) -> RowOutcome {
        let response = self.bar_icon(icon);
        let (ui, rest) = self.split();
        let keyed = response.has_focus();
        let command = list::macro_row_menu(ui, rest.theme, &response, keyed, menu);
        if let Some(command) = command {
            let path = menu.path.clone();
            rest.intents.push(Intent::Run(path, command));
        }
        RowOutcome::of(&response, command)
    }

    /// The line between two parts of the bar's icons, centred as they are.
    pub fn bar_separator(&mut self) {
        let theme = self.theme;
        crate::layout::bar_column(self.ui, |ui| crate::widgets::row_separator(ui, theme));
    }

    /// The magnifier at the top of the bar. Its submenu is the whole `list`,
    /// whose search takes the keyboard; `/` opens it too. It is lit while a
    /// search `filters` what the page shows.
    pub fn bar_list(
        &mut self,
        list: &str,
        filters: bool,
        problem: Option<&ProblemMark>,
        contents: impl FnOnce(&mut ShowCx<'_>),
    ) {
        let open = self.cx.submenu == Some(Submenu::List);
        let icon = BarIcon {
            saved: &[],
            stand_in: ActionIconSpec::Glyph(glyph::MAGNIFYING_GLASS),
            label: &format!("All {list}"),
            count: None,
            selected: open || filters,
            problem,
        };
        let opened = self.bar_submenu(&icon, Submenu::List, contents);
        let asked = !open && list::slash_pressed(self.ui);
        if asked {
            self.open_submenu(Submenu::List);
        }
        if opened || asked {
            list::ask_search(self.ui.ctx(), list);
        }
    }

    /// An icon that opens the submenu `of` with a click and, while it is
    /// open, what `contents` shows in it. A click on the icon of the open one
    /// closes it. While another is open the pointer passing over the icon
    /// switches to this one. Returns whether it opens now.
    pub fn bar_submenu(
        &mut self,
        icon: &BarIcon<'_>,
        of: Submenu,
        contents: impl FnOnce(&mut ShowCx<'_>),
    ) -> bool {
        let anchor = self.bar_icon(icon);
        self.submenu_from(&anchor, of, contents)
    }

    /// A [`Self::bar_submenu`] from a button among [`Self::foot_tabs`],
    /// which keeps its frame while the submenu is open.
    pub fn foot_submenu(
        &mut self,
        icon: ActionIconSpec,
        label: &str,
        kind: ButtonKind,
        of: Submenu,
        contents: impl FnOnce(&mut ShowCx<'_>),
    ) {
        let open = self.cx.submenu.as_ref() == Some(&of);
        let color = kind.color(self.ui, self.theme);
        let anchor = toggle_response(self.ui, RowIcon::Spec(icon), label, color, open);
        self.submenu_from(&anchor, of, contents);
    }

    /// What [`Self::bar_submenu`] does with its icon, `anchor`.
    fn submenu_from(
        &mut self,
        anchor: &egui::Response,
        of: Submenu,
        contents: impl FnOnce(&mut ShowCx<'_>),
    ) -> bool {
        let open = self.cx.submenu.as_ref() == Some(&of);
        if open {
            self.submenu(anchor, &of, contents);
        }
        let ctx = self.ui.ctx();
        if anchor.clicked() {
            let passed: bool = temp_state(ctx, passed_id());
            if open && !passed {
                self.intent(Intent::Submenu(None));
                return false;
            }
            self.open_submenu(of);
            return !open;
        }
        // Only while it moves: `/` may open one with the pointer at rest here.
        let passes = self.cx.submenu.is_some()
            && !open
            && !self.cx.submenu_held
            && anchor.hovered()
            && ctx.input(|input| input.pointer.delta() != egui::Vec2::ZERO)
            && !crate::surface::popup_open(ctx);
        if passes {
            self.show_submenu(of, true);
        }
        passes
    }

    /// Open the submenu `of`, as a click on its icon does.
    pub fn open_submenu(&mut self, of: Submenu) {
        self.show_submenu(of, false);
    }

    fn show_submenu(&mut self, of: Submenu, passed: bool) {
        set_temp_state(self.ui.ctx(), passed_id(), passed);
        self.intent(Intent::Submenu(Some(of)));
    }

    /// The open submenu `of`, beside its icon `anchor`. A press outside or
    /// Esc closes it; one on its own icon is that icon's.
    fn submenu(
        &mut self,
        anchor: &egui::Response,
        of: &Submenu,
        contents: impl FnOnce(&mut ShowCx<'_>),
    ) {
        let path = self.path.clone();
        let (ui, mut rest) = self.split();
        rest.rows = RowCount::start();
        let id = ui.make_persistent_id((&path, of));
        let gap = (ui.clip_rect().right() - anchor.rect.right()).max(0.0);
        let mut stays = true;
        crate::surface::Surface::submenu(id, anchor, gap, &mut stays).show(ui, |ui| {
            // As wide whatever it lists, so that a search does not resize it.
            ui.set_width(ui.available_width());
            contents(&mut rest.at(ui, path));
        });
        // The press that closes it may be on the icon of another.
        let switched = |intent: &Intent| matches!(intent, Intent::Submenu(Some(_)));
        if !stays && !anchor.clicked() && !self.intents.iter().any(switched) {
            self.intent(Intent::Submenu(None));
        }
    }

    /// The `contents` of a submenu that scroll by themselves, in the room of
    /// `lines` list rows, or all there is.
    pub fn list_room(&mut self, lines: usize, contents: impl FnOnce(&mut ShowCx<'_>)) {
        let path = self.path.clone();
        let (ui, mut rest) = self.split();
        let room = ui.available_size();
        let spacing = ui.spacing();
        let height = lines as f32 * (spacing.interact_size.y + spacing.item_spacing.y);
        let size = egui::vec2(room.x, height.min(room.y));
        ui.allocate_ui(size, |ui| contents(&mut rest.at(ui, path)));
    }
}
