//! The eframe frame loop: per-frame logic (tray, hotkeys, picks, close
//! handling), painting the shell, and the root viewport's clear and border.

use super::SqyreApp;
use crate::{services, shell};
use eframe::egui;
use sqyre_persist::CatalogView;
use sqyre_ui::layout::{focus_nav, window_frame};
use sqyre_ui::theme;

impl SqyreApp {
    /// Route a finished [`services::file_dialogs::request`] to the panel that asked for it.
    fn apply_picked_file(&mut self, ctx: &egui::Context) {
        if services::file_dialogs::pending() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
        let Some(picked) = services::file_dialogs::take_picked() else {
            return;
        };
        match picked.purpose {
            sqyre_ui::host::file_pick::PickPurpose::IconVariant => {
                self.data_editor.add_picked_variant(
                    CatalogView::from(&self.workspace.catalog),
                    &mut self.assets.icon_cache,
                    self.settings_ui.settings(),
                    picked.path,
                )
            }
            sqyre_ui::host::file_pick::PickPurpose::MaskImage => {
                self.data_editor.upload_mask_image(
                    CatalogView::from(&self.workspace.catalog),
                    &mut self.assets.icon_cache,
                    picked.path,
                )
            }
            purpose @ (sqyre_ui::host::file_pick::PickPurpose::RestoreBackup
            | sqyre_ui::host::file_pick::PickPurpose::SqyreLocation
            | sqyre_ui::host::file_pick::PickPurpose::HostSqyreLocation
            | sqyre_ui::host::file_pick::PickPurpose::FinishSound
            | sqyre_ui::host::file_pick::PickPurpose::AddSound
            | sqyre_ui::host::file_pick::PickPurpose::DeleteSound
            | sqyre_ui::host::file_pick::PickPurpose::BackupDir) => {
                self.settings_ui.apply_pick(purpose, picked.path);
            }
        }
    }
}

impl eframe::App for SqyreApp {
    fn logic(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // Earliest chance to hand the pointer serial to xdg_toplevel.resize —
        // before tray/hotkey work and before any paint. Late BeginResize is what
        // made the window lurch, then sit still, then catch up.

        if !self.settings_ui.settings().ui.window_decorations {
            window_frame::poll_borderless_resize_start(ctx);
            if window_frame::is_borderless_resize_active() {
                return;
            }
        }
        #[cfg(feature = "native-runtime")]
        crate::startup::mem_diag::tick(ctx);

        self.tray.poll_commands(ctx, frame);
        // Runs while minimized: eframe skips `ui` for a hidden root viewport.
        #[cfg(feature = "native-runtime")]
        {
            let enabled = self
                .settings_ui
                .settings()
                .runtime
                .hotkey_tags_while_focused;
            if let Some(tags) = self.hotkey.hotkey_focus_tags.poll(
                enabled,
                sqyre_persist::CatalogView::from(&self.workspace.catalog),
            ) {
                self.set_hotkey_tag_filters(tags);
            }
        }
        // Sync the panic key into the hotkey hook's shared slot (Settings edits
        // apply without restarting the hook thread).
        {
            let configured = &self.settings_ui.settings().runtime.panic_key;
            if *self.hotkey.panic_key_slot.read() != *configured {
                *self.hotkey.panic_key_slot.write() = configured.clone();
            }
        }
        self.add_action_picker
            .sync_from_settings(self.settings_ui.settings());
        self.drain_pending_hotkey_macros(ctx);
        #[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
        self.drain_overlay_context_actions(ctx);
        #[cfg(all(target_os = "android", feature = "native-runtime"))]
        if let Some(name) = crate::app::run::take_android_overlay_started() {
            if let Some(idx) = self
                .workspace
                .macros
                .iter()
                .position(|m| m.name.eq_ignore_ascii_case(&name))
            {
                self.workspace.selected_macro = idx;
                self.tree.last_exec_follow = None;
                self.run_session.logs_state.clear();
            }
        }
        if let Some(name) = self.poll_native_hotkey_chooser(ctx) {
            self.start_chosen_macro(name, ctx);
        }
        self.poll_hotkey_chooser_escape(ctx);
        #[cfg(all(feature = "native-runtime", feature = "overlay-buttons"))]
        self.poll_quick_access_escape(ctx);
        self.start_deferred_pick(ctx);
        self.apply_picked_file(ctx);
        // Unmap as soon as the WM asks to close so portal/tray/wgpu teardown
        // is not user-visible (Drop alone was finishing in <1s while the window
        // stayed up for ~2s afterward).
        #[cfg(feature = "native-runtime")]
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.settings_ui.settings().data.close_to_tray && self.tray.is_active() {
                sqyre_ports::mark_site("app:close_to_tray");
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.tray.hide(ctx, frame);
            } else {
                sqyre_ports::set_process_exiting();
                sqyre_ports::mark_site("app:close_requested");
                if let Some(win) = frame.winit_window().or(self.tray.root_window()) {
                    win.set_visible(false);
                }
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            }
        }
    }

    // egui-winit fills safe-area insets only on iOS.
    #[cfg(target_os = "android")]
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        let px = sqyre_android::insets().get();
        let ppp = ctx.pixels_per_point();
        raw_input.safe_area_insets = Some(egui::SafeAreaInsets(egui::epaint::MarginF32 {
            left: f32::from(px.left) / ppp,
            right: f32::from(px.right) / ppp,
            top: f32::from(px.top) / ppp,
            bottom: f32::from(px.bottom) / ppp,
        }));
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        focus_nav::lock_to_window(ui.ctx());
        #[cfg(feature = "native-runtime")]
        if sqyre_ports::pipewire_stream_waking() {
            ui.ctx()
                .request_repaint_after(sqyre_ui::widgets::SPINNER_TICK);
        }

        let borderless = !self.settings_ui.settings().ui.window_decorations;

        // Poll background tasks before floating windows so Settings sees fresh update state.
        shell::sync_frame_state(self, ui.ctx());
        #[cfg(all(not(target_arch = "wasm32"), feature = "native-runtime"))]
        if self.recording_suppresses_shell() {
            // Poll grab/snapshot while the main window is unmapped. If the
            // completing click lands this frame, fall through so visibility is
            // restored and Data Editor can take the recorded point/area —
            // otherwise the wake poller stops and the frozen cover stays up.
            self.sync_recording_overlay(ui.ctx());
            if self.hotkey.screen_click.is_armed() || self.hotkey.macro_record_bridge.is_armed() {
                return;
            }
            self.update_recording_visibility(ui.ctx());
        }

        if self.tray.application_hidden() {
            return;
        }

        sqyre_ui::action_tooltip::claim_view_tip_scroll(ui.ctx());
        shell::leave_hidden_page(self);
        shell::show_floating_windows(self, ui.ctx());

        // The root viewport is transparent; translucent panel separators sit in
        // gaps between panel fills and would show the desktop through them.
        ui.painter()
            .rect_filled(ui.ctx().viewport_rect(), 0.0, ui.visuals().panel_fill);

        // The root Ui spans the whole viewport, including Android's system bars.
        let content = ui.ctx().content_rect();
        ui.scope_builder(egui::UiBuilder::new().max_rect(content), |ui| {
            shell::show_panels(self, ui);
        });

        // After tips/panels paint so tooltip preview outlines apply this frame.
        self.sync_recording_overlay(ui.ctx());
        #[cfg(feature = "native-runtime")]
        self.overlay.click_fx_overlay.sync(
            &self.run_session.click_fx,
            self.settings_ui.settings().runtime.click_flash_ms,
            self.settings_ui.settings().runtime.click_effect,
        );

        if self.settings_ui.settings().ui.window_border {
            paint_window_border(ui.ctx());
        }

        if borderless {
            window_frame::handle_borderless_resize(ui.ctx());
        }

        // A builder owns the macro page middle; skip shortcuts/palette while one shows.
        if self.shell.macro_center != shell::MacroCenter::MacroTree {
            return;
        }
        #[cfg(feature = "native-runtime")]
        if self.lifecycle.permissions_intro.is_some() {
            return;
        }
        shell::handle_shortcuts(self, ui);
        shell::show_command_palette(self, ui.ctx());
    }

    /// Fully transparent clear so deferred overlay viewports (`with_transparent(true)`)
    /// don't paint eframe's default dark plate behind the gold chrome.
    ///
    /// During a client-side borderless resize the clear stays opaque panel fill
    /// while UI still paints live — a transparent clear + wgpu surface recreate
    /// flashes the desktop each configure. On wasm there are no transparent OS
    /// overlay windows — an opaque clear keeps a panic/blank frame from looking
    /// like the page body color bleeding through.
    /// Persist every piece of UI: egui `Memory` (incl. `PanelState` + chrome) across restarts.
    fn persist_egui_memory(&self) -> bool {
        true
    }

    fn save(&mut self, _storage: &mut dyn eframe::Storage) {}

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        if window_frame::is_borderless_resize_active() {
            egui::Rgba::from(visuals.panel_fill).to_array()
        } else {
            [0.0, 0.0, 0.0, 0.0]
        }
    }
}

fn paint_window_border(ctx: &egui::Context) {
    let stroke = theme::tokens().split_stroke();
    ctx.layer_painter(egui::LayerId::new(
        egui::Order::Foreground,
        egui::Id::new("sqyre_window_border"),
    ))
    .rect_stroke(
        ctx.content_rect(),
        f32::from(theme::RADIUS_LG),
        stroke,
        egui::StrokeKind::Inside,
    );
}
