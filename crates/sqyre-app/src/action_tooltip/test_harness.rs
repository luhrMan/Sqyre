//! Shared headless hosts for view/edit tip interaction tests.

use super::edit_shell::edit_tip_area_id;
use super::view::view_tip_area_id;
use super::{show, TooltipState};
use crate::paint_ctx::{CatalogPaint, RecordBridges, TipUiCtx, VarTheme};
use eframe::egui;
use sqyre_domain::{root_loop, Action, ActionId, Macro};

/// Common paint/record/deps stack behind [`show`].
pub(super) struct TipHarness {
    pub ctx: egui::Context,
    pub state: TooltipState,
    pub macro_: Macro,
    pub catalog: sqyre_persist::ProgramCatalog,
    pub icons: crate::icon_cache::IconCache,
    pub previews: crate::preview_tooltip::PreviewTooltipCache,
    pub key_record: crate::key_record::KeyRecordUi,
    pub hotkey_record: crate::hotkey_record::HotkeyRecordUi,
    pub macro_hotkeys: sqyre_hotkeys::MacroHotkeyBridge,
    pub screen_click: sqyre_hotkeys::ScreenClickBridge,
    pub known_vars: sqyre_domain::KnownVariableNames,
    pub macros: Vec<(String, Vec<String>)>,
    pub time: f64,
    pub screen: egui::Vec2,
}

impl TipHarness {
    pub fn from_macro(macro_: Macro, state: TooltipState) -> Self {
        let known_vars = sqyre_domain::collect_known_variable_names(&macro_);
        let macros = vec![(macro_.name.clone(), macro_.tags.clone())];
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx);
        Self {
            ctx,
            state,
            macro_,
            catalog: sqyre_persist::ProgramCatalog::default(),
            icons: crate::icon_cache::IconCache::new(),
            previews: crate::preview_tooltip::PreviewTooltipCache::new(),
            key_record: crate::key_record::KeyRecordUi::default(),
            hotkey_record: crate::hotkey_record::HotkeyRecordUi::default(),
            macro_hotkeys: sqyre_hotkeys::MacroHotkeyBridge::new(),
            screen_click: sqyre_hotkeys::ScreenClickBridge::new(),
            known_vars,
            macros,
            time: 0.0,
            screen: egui::vec2(900.0, 700.0),
        }
    }

    pub fn from_action(action: &Action, state: TooltipState) -> Self {
        Self::from_macro(
            Macro {
                name: "m".into(),
                root: root_loop(vec![action.clone()]),
                global_delay: 0,
                keyboard_delay: 25,
                mouse_delay: 25,
                hotkey: Vec::new(),
                hotkey_trigger: String::new(),
                tags: Vec::new(),
                variable_decls: Vec::new(),
                variables: Default::default(),
            },
            state,
        )
    }

    pub fn pointer(pos: egui::Pos2, pressed: bool) -> Vec<egui::Event> {
        Self::pointer_button(pos, egui::PointerButton::Primary, pressed)
    }

    pub fn pointer_button(
        pos: egui::Pos2,
        button: egui::PointerButton,
        pressed: bool,
    ) -> Vec<egui::Event> {
        vec![
            egui::Event::PointerMoved(pos),
            egui::Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: egui::Modifiers::NONE,
            },
        ]
    }

    /// Run one frame of [`show`]. `before` paints optional chrome (e.g. a shield).
    pub fn frame_with(
        &mut self,
        events: Vec<egui::Event>,
        mut before: impl FnMut(&mut egui::Ui),
    ) -> (Vec<ActionId>, egui::FullOutput) {
        self.time += 0.1;
        let ctx = self.ctx.clone();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, self.screen)),
            time: Some(self.time),
            predicted_dt: 0.1,
            events,
            ..Default::default()
        };
        let mut discarded = Vec::new();
        let out = ctx.run_ui(input, |ui| {
            before(ui);
            let mut tip = TipUiCtx {
                paint: CatalogPaint {
                    catalog: sqyre_persist::CatalogView::from(&self.catalog),
                    icons: &mut self.icons,
                    previews: &mut self.previews,
                },
                theme: VarTheme {
                    known_vars: &self.known_vars,
                    is_dark: true,
                },
                bridges: RecordBridges {
                    key_record: &mut self.key_record,
                    hotkey_record: &mut self.hotkey_record,
                    macro_hotkeys: &self.macro_hotkeys,
                    screen_click: &self.screen_click,
                },
                compact_program_headers: false,
                pending_scale: None,
            };
            discarded = show(
                &mut self.state,
                ui.ctx(),
                &mut self.macro_,
                &self.macros,
                &mut tip,
                |_| {},
            );
        });
        (discarded, out)
    }

    pub fn frame(&mut self, events: Vec<egui::Event>) -> Vec<ActionId> {
        let (discarded, out) = self.frame_with(events, |_| {});
        out.drop_without_applying_deltas();
        discarded
    }
}

/// Hosts a pinned view tip across frames for outside-click / drag tests.
pub(super) struct ViewTipHost {
    pub harness: TipHarness,
    pub action_id: ActionId,
}

impl ViewTipHost {
    pub fn pinned(action: &Action, at: egui::Pos2) -> Self {
        let mut state = TooltipState::Hidden;
        state.pin_view(action.id, at);
        Self {
            harness: TipHarness::from_action(action, state),
            action_id: action.id,
        }
    }

    pub fn frame(&mut self, events: Vec<egui::Event>) {
        let _ = self.harness.frame(events);
    }

    pub fn tip_rect(&self) -> egui::Rect {
        self.harness
            .ctx
            .memory(|m| m.area_rect(view_tip_area_id(self.action_id)))
            .expect("pinned view tip area")
    }

    pub fn is_pinned(&self) -> bool {
        self.harness.state.is_view_pinned()
    }

    pub fn pin_drag(&self) -> egui::Vec2 {
        match &self.harness.state {
            TooltipState::View { pin_drag, .. } => *pin_drag,
            _ => egui::Vec2::ZERO,
        }
    }
}

/// Hosts one edit tooltip across frames so pointer events can dismiss it.
pub(super) struct EditTipHost {
    pub harness: TipHarness,
    pub discarded: Vec<ActionId>,
    /// Foreground shield at the origin, covering clicks that must not dismiss.
    pub shield: bool,
}

impl EditTipHost {
    pub fn open(action: &Action, anchor: egui::Pos2, provisional: bool) -> Self {
        let mut state = TooltipState::Hidden;
        if provisional {
            state.open_edit_new(action, anchor, Vec::new());
        } else {
            state.open_edit(action, anchor);
        }
        Self {
            harness: TipHarness::from_action(action, state),
            discarded: Vec::new(),
            shield: false,
        }
    }

    pub fn open_macro(macro_: Macro, action: &Action, anchor: egui::Pos2) -> Self {
        let mut state = TooltipState::Hidden;
        state.open_edit(action, anchor);
        Self {
            harness: TipHarness::from_macro(macro_, state),
            discarded: Vec::new(),
            shield: false,
        }
    }

    pub fn with_screen(mut self, screen: egui::Vec2) -> Self {
        self.harness.screen = screen;
        self
    }

    pub fn frame(&mut self, events: Vec<egui::Event>) {
        let shield = self.shield;
        let (discarded, out) = self.harness.frame_with(events, |ui| {
            if shield {
                egui::Area::new(egui::Id::new("edit_tip_test_shield"))
                    .order(egui::Order::Foreground)
                    .fixed_pos(egui::Pos2::ZERO)
                    .interactable(true)
                    .show(ui.ctx(), |ui| {
                        ui.allocate_exact_size(egui::vec2(64.0, 64.0), egui::Sense::click());
                    });
            }
        });
        self.discarded = discarded;
        out.drop_without_applying_deltas();
    }

    /// Press and release in one frame — the shape of the click that opens the editor.
    pub fn click_same_frame(&mut self, pos: egui::Pos2) {
        let mut events = TipHarness::pointer(pos, true);
        events.extend(TipHarness::pointer(pos, false));
        self.frame(events);
    }

    pub fn click(&mut self, pos: egui::Pos2) {
        self.frame(TipHarness::pointer(pos, true));
        self.frame(TipHarness::pointer(pos, false));
    }

    pub fn editing(&self) -> bool {
        self.harness.state.is_editing()
    }

    pub fn window_rect(&self) -> egui::Rect {
        let id = self.harness.state.action_id().expect("edit open");
        self.harness
            .ctx
            .memory(|m| m.area_rect(edit_tip_area_id(id)))
            .expect("edit window rect")
    }

    pub fn close_button_center(&self) -> egui::Pos2 {
        let id = self.harness.state.action_id().expect("edit open");
        let layer = egui::LayerId::new(egui::Order::Middle, edit_tip_area_id(id));
        let win = self.window_rect();
        // Header band: the Close icon is the rightmost roughly-square button.
        // Resize grips are thin strips and sit outside this filter.
        let header_bottom = win.top() + 64.0;
        self.harness
            .ctx
            .viewport(|v| {
                v.prev_pass
                    .widgets
                    .get_layer(layer)
                    .filter(|w| {
                        let size = w.rect.size();
                        w.sense.senses_click()
                            && w.enabled
                            && w.rect.center().y <= header_bottom
                            && size.x >= 12.0
                            && size.y >= 12.0
                            && (size.x - size.y).abs() < 16.0
                    })
                    .max_by(|a, b| a.rect.right().total_cmp(&b.rect.right()))
                    .map(|w| w.rect.center())
            })
            .expect("close button in the edit header")
    }
}
