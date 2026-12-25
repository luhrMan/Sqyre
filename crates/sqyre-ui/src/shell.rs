//! The eframe shell glue: builds the one `egui::Style` and font
//! definitions from theme data (decision 1), drives frames, and
//! applies intents after each frame. The theme names no egui type;
//! this module is where theme values become egui objects.

use sqyre_theme::{Line, Size, Space, TextRole, Theme, PHOSPHOR_FAMILY, PHOSPHOR_FILL_FAMILY};

use crate::path::Path;
use crate::view::{App, ShowCx, View};

/// What `run` needs from the app binary: window title/id/size. The
/// look is the app's, carried per frame ([`Frame::theme`]).
pub struct ShellOptions {
    pub title: String,
    pub app_id: &'static str,
    pub size: [f32; 2],
    /// Told the main window's X11 id, when it has one.
    pub on_x11_window: Option<fn(u64)>,
}

impl Default for ShellOptions {
    fn default() -> Self {
        Self {
            title: "Sqyre".to_string(),
            app_id: "com.sqyre.app",
            size: [960.0, 640.0],
            on_x11_window: None,
        }
    }
}

/// Why the shell could not start.
#[derive(Debug, thiserror::Error)]
pub enum RunError {
    #[error("could not start the window: {0}")]
    Native(#[from] eframe::Error),
}

pub(crate) fn to_egui_color(color: sqyre_theme::Color) -> egui::Color32 {
    let [r, g, b, a] = color.to_rgba();
    egui::Color32::from_rgba_unmultiplied(r, g, b, a)
}

pub(crate) fn readable_on(color: egui::Color32) -> egui::Color32 {
    let [r, g, b, _] = color.to_srgba_unmultiplied();
    to_egui_color(sqyre_theme::Color::rgb(r, g, b).readable_on())
}

/// Dark visuals mapped from the theme palette (today's `dark_visuals`).
fn build_visuals(theme: &Theme) -> egui::Visuals {
    let p = theme.palette();
    let c = to_egui_color;
    let mut v = egui::Visuals::dark();
    v.hyperlink_color = c(p.accent);
    v.error_fg_color = c(p.danger);
    v.warn_fg_color = c(p.warning);
    v.selection.bg_fill = c(p.accent_selected);
    v.selection.stroke = egui::Stroke::new(Line::Hairline.width(), c(p.brand_cream));
    v.widgets.noninteractive.bg_stroke =
        egui::Stroke::new(Line::Hairline.width(), c(p.accent_line));
    v.widgets.noninteractive.fg_stroke.color = c(p.text_muted);
    v.widgets.hovered.bg_stroke = egui::Stroke::new(Line::Hairline.width(), c(p.accent));
    v.widgets.hovered.weak_bg_fill = c(p.accent_tint);
    v.widgets.hovered.bg_fill = c(p.accent_hover);
    v.widgets.active.bg_stroke = egui::Stroke::new(Line::Hairline.width(), c(p.accent));
    v.widgets.active.weak_bg_fill = c(p.accent_pressed);
    v.widgets.open.bg_stroke = egui::Stroke::new(Line::Hairline.width(), c(p.accent_line));
    v.window_stroke = egui::Stroke::new(Line::Hairline.width(), c(p.accent));
    v.text_cursor.stroke = egui::Stroke::new(Line::Focus.width(), c(p.accent));
    v
}

fn build_style(theme: &Theme) -> egui::Style {
    let mut style = egui::Style {
        visuals: build_visuals(theme),
        ..Default::default()
    };
    let proportional = |role| egui::FontId::proportional(theme.text_size(role));
    style
        .text_styles
        .insert(egui::TextStyle::Small, proportional(TextRole::Small));
    style
        .text_styles
        .insert(egui::TextStyle::Body, proportional(TextRole::Body));
    style
        .text_styles
        .insert(egui::TextStyle::Button, proportional(TextRole::Button));
    style
        .text_styles
        .insert(egui::TextStyle::Heading, proportional(TextRole::Heading));
    style.text_styles.insert(
        egui::TextStyle::Monospace,
        egui::FontId::monospace(theme.text_size(TextRole::Monospace)),
    );
    // Spacing from the theme scales (`layout.md`): one gap, one
    // control height (icon box plus button padding), tight panels
    // and menus, and a thin scrollbar hard against the edge with
    // no outer gap.
    let spacing = &mut style.spacing;
    let gap = theme.space(Space::Sm);
    spacing.item_spacing = egui::vec2(gap, gap);
    spacing.button_padding = egui::vec2(gap, gap);
    spacing.interact_size = egui::vec2(Size::ScrollMin.points(), Size::Icon.points() + gap * 2.0);
    spacing.indent = Size::Icon.points();
    spacing.window_margin = egui::Margin::same(gap as i8);
    spacing.menu_margin = egui::Margin::same(gap as i8);
    spacing.icon_width = Size::Icon.points();
    spacing.icon_width_inner = Size::IconMark.points();
    spacing.icon_spacing = gap;
    spacing.slider_width = Size::EditorMin.points() + gap;
    // The widest an editor ever asks to be (`layout.md`): every
    // bounded editor's width caps here, so no editor's size is
    // ever derived from its container's size alone — the loop
    // that makes widgets grow or shrink frame after frame
    // inside auto-sized windows, popups and modals.
    spacing.text_edit_width = Size::EditorMin.points() * 3.0 + gap;
    spacing.scroll.bar_width = Size::ScrollBar.points();
    spacing.scroll.bar_inner_margin = gap;
    spacing.scroll.bar_outer_margin = theme.space(Space::None);
    spacing.scroll.handle_min_length = Size::ScrollMin.points();
    style
}

fn build_fonts(mono_ui: bool) -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    egui_phosphor::add_font_bytes_as_family(
        &mut fonts,
        PHOSPHOR_FILL_FAMILY,
        egui_phosphor::Variant::Fill.font_bytes(),
    );
    // The regular family resolves to the icon font alone; fill glyphs
    // are picked by their named family (same codepoints).
    fonts.families.insert(
        egui::FontFamily::Name(PHOSPHOR_FAMILY.into()),
        vec![PHOSPHOR_FAMILY.to_owned()],
    );
    // Hack in the proportional fallback chain so geometric/arrow
    // symbols are available (today's standard-family placement); first
    // in it, all text is monospace and the rest still fall back.
    if let Some(prop) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        prop.retain(|name| name != "Hack");
        let standard = prop.iter().position(|n| n == "Ubuntu-Light");
        let insert_at = if mono_ui {
            0
        } else {
            standard.map_or(0, |i| i + 1)
        };
        prop.insert(insert_at, "Hack".to_owned());
    }
    fonts
}

pub(crate) fn install(ctx: &egui::Context, theme: &Theme) {
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, build_visuals(theme));
    ctx.set_fonts(build_fonts(theme.mono_ui()));
    ctx.set_zoom_factor(theme.zoom());
    ctx.set_global_style(build_style(theme));
}

/// What the shell remembers between frames.
#[derive(Default)]
pub(crate) struct Shell {
    installed: Option<Theme>,
    frames: u32,
    textures: crate::widgets::texture::TextureStore,
    window_hidden: bool,
    /// The tray-hidden state the previous frame left, for the
    /// focus-on-remap below.
    tray_hidden: bool,
    /// The app asked to quit: its close is not the user's.
    quitting: bool,
}

impl Shell {
    /// The half of a frame that also runs while the window cannot be
    /// seen (minimized, covered or unmapped), when eframe draws
    /// nothing: the app takes what arrived from outside the window.
    pub(crate) fn poll<A: App>(&mut self, ctx: &egui::Context, app: &mut A) {
        app.jobs().attach(ctx.clone());
        app.poll();
        let unseen = ctx.input(|i| i.viewport().visible()) == Some(false);
        if unseen || self.window_hidden {
            // What `show` does around the drawing, with none to do.
            self.follow_window(ctx, app.frame().cx);
            app.apply(Vec::new());
        }
    }

    /// The drawing half: install the look when the app's theme
    /// changes, show the root, apply intents.
    pub(crate) fn show<A: App>(&mut self, ui: &mut egui::Ui, app: &mut A) {
        // egui panel rects settle over the first frames (the centre
        // panel's rect comes from the previous frame's panel widths);
        // request a few extra frames so the layout the user sees is the
        // settled one, not the first frame's overlap.
        if self.frames < 3 {
            crate::Repaint::Tick.apply(ui.ctx());
        }
        self.frames = self.frames.saturating_add(1);
        let mut intents = Vec::new();
        {
            let crate::view::Frame {
                mut root,
                cx,
                theme,
            } = app.frame();
            if self.installed != Some(theme) {
                let decorations = theme.window().decorations;
                // A window opens with the desktop's.
                if self.installed.is_none_or(|was| was.window().decorations) != decorations {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Decorations(decorations));
                }
                install(ui.ctx(), &theme);
                self.installed = Some(theme);
            }
            self.follow_window(ui.ctx(), cx);
            if !self.window_hidden {
                let mut show_cx = ShowCx::new(
                    ui,
                    Path::root(),
                    cx,
                    &mut intents,
                    &theme,
                    &mut self.textures,
                );
                root.show(&mut show_cx);
                crate::window_frame::show(ui.ctx(), &theme);
            }
        }
        if !intents.is_empty() {
            app.apply(intents);
        }
    }

    /// Do what the app asks of its window: hide or show it, focus it,
    /// close it.
    fn follow_window(&mut self, ctx: &egui::Context, cx: &dyn crate::ViewCx) {
        // Hidden for an armed capture (`recording-input.md`) or in
        // the system tray: the window unmaps and no panels show, but
        // polling goes on (a tick pace) so the app follows the
        // capture to its finish and the tray's picks to theirs.
        let now_tray_hidden = cx.tray_hidden();
        let now_hidden = cx.hidden_for_recording() || now_tray_hidden;
        if now_hidden != self.window_hidden {
            self.window_hidden = now_hidden;
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(!now_hidden));
            // Coming back from the tray (its Focus, toggle or left
            // click) focuses the window it remaps; a capture's unhide
            // leaves focus to the window manager.
            if !now_hidden && self.tray_hidden {
                ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            }
        }
        self.tray_hidden = now_tray_hidden;
        if cx.take_focus_request() {
            // X11 does not focus a minimized window.
            if ctx.input(|i| i.viewport().minimized == Some(true)) {
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        let closed = ctx.input(|i| i.viewport().close_requested());
        if closed && !self.quitting && cx.window_closed() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            // The app hears of it when it is next polled.
            crate::Repaint::Tick.apply(ctx);
        }
        if cx.take_quit_request() {
            self.quitting = true;
            // Hide first, then close: quitting must not map the
            // window just to tear it down.
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if now_hidden {
            crate::Repaint::Tick.apply(ctx);
        }
    }
}

struct ShellApp<A: App> {
    app: A,
    shell: Shell,
}

impl<A: App + 'static> eframe::App for ShellApp<A> {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.shell.poll(ctx, &mut self.app);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.shell.show(ui, &mut self.app);
    }

    fn persist_egui_memory(&self) -> bool {
        true
    }
}

/// Run the app under Android's `NativeActivity`: the activity's
/// app handle drives the event loop, and Glow renders (wgpu would
/// pick Vulkan, which crashes the emulator's SwiftShader host
/// renderer and is unreliable on older phone drivers).
#[cfg(target_os = "android")]
pub fn run_android<A: App + 'static>(
    options: ShellOptions,
    app: A,
    android_app: winit::platform::android::activity::AndroidApp,
) -> Result<(), RunError> {
    let viewport = egui::ViewportBuilder::default()
        .with_inner_size([options.size[0], options.size[1]])
        .with_title(&options.title)
        .with_resizable(true);
    let native_options = eframe::NativeOptions {
        viewport,
        renderer: eframe::Renderer::Glow,
        android_app: Some(android_app),
        ..Default::default()
    };
    let app_id = options.app_id.to_string();
    eframe::run_native(
        &app_id,
        native_options,
        Box::new(move |_creation| {
            Ok(Box::new(ShellApp {
                app,
                shell: Shell::default(),
            }))
        }),
    )?;
    Ok(())
}

/// The native window icon (title bar, taskbar, Alt-Tab) from the
/// brand SVG, at the old app's 256px.
fn window_icon() -> egui::IconData {
    match sqyre_theme::app_icon::app_icon_rgba(256) {
        Some((rgba, width, height)) => egui::IconData {
            rgba,
            width,
            height,
        },
        None => egui::IconData::default(),
    }
}

/// Run on X11 wherever there is an X server, XWayland included: a native
/// Wayland window cannot be hidden, so it could go neither to the tray nor
/// out of the way of a recording.
#[cfg(target_os = "linux")]
fn prefer_x11() -> Option<eframe::EventLoopBuilderHook> {
    use winit::platform::x11::EventLoopBuilderExtX11 as _;
    let display = crate::env::var_os("DISPLAY")?;
    if !x_server_answers(&display.to_string_lossy()) {
        sqyre_ports::diag::note("ui: DISPLAY names no X server; the window uses Wayland");
        return None;
    }
    sqyre_ports::diag::note("ui: the window uses X11");
    Some(Box::new(|builder| {
        builder.with_x11();
    }))
}

/// Whether the X server `display` names takes connections. One on another
/// machine is taken at its word.
#[cfg(target_os = "linux")]
fn x_server_answers(display: &str) -> bool {
    use std::os::linux::net::SocketAddrExt as _;
    use std::os::unix::net::{SocketAddr, UnixStream};
    let Some(number) = display.strip_prefix(':').or(display.strip_prefix("unix:")) else {
        return !display.is_empty();
    };
    let number = number.split('.').next().unwrap_or_default();
    let path = format!("/tmp/.X11-unix/X{number}");
    UnixStream::connect(&path).is_ok()
        || SocketAddr::from_abstract_name(&path)
            .and_then(|address| UnixStream::connect_addr(&address))
            .is_ok()
}

#[cfg(target_os = "linux")]
fn x11_window(creation: &eframe::CreationContext<'_>) -> Option<u64> {
    use winit::raw_window_handle::{HasWindowHandle as _, RawWindowHandle};
    match creation.window_handle().ok()?.as_raw() {
        RawWindowHandle::Xlib(window) => Some(window.window),
        RawWindowHandle::Xcb(window) => Some(u64::from(window.window.get())),
        _ => None,
    }
}

/// Run the app in its window until closed.
pub fn run<A: App + 'static>(options: ShellOptions, app: A) -> Result<(), RunError> {
    #[cfg(target_os = "linux")]
    crate::desktop_entry::install(options.app_id, &options.title);
    let viewport = egui::ViewportBuilder::default()
        .with_inner_size([options.size[0], options.size[1]])
        .with_title(&options.title)
        .with_app_id(options.app_id)
        .with_icon(window_icon())
        .with_resizable(true);
    let native_options = eframe::NativeOptions {
        viewport,
        #[cfg(target_os = "linux")]
        event_loop_builder: prefer_x11(),
        ..Default::default()
    };
    let app_id = options.app_id.to_string();
    eframe::run_native(
        &app_id,
        native_options,
        Box::new(move |_creation| {
            #[cfg(target_os = "linux")]
            if let (Some(made), Some(window)) = (options.on_x11_window, x11_window(_creation)) {
                made(window);
            }
            Ok(Box::new(ShellApp {
                app,
                shell: Shell::default(),
            }))
        }),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_theme::{Density, Palette};

    #[test]
    fn window_icon_rasterizes() {
        let icon = window_icon();
        assert!(icon.width > 0 && icon.height > 0);
        assert_eq!(icon.rgba.len(), (icon.width * icon.height * 4) as usize);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn only_an_x_server_that_answers_is_used() {
        assert!(!x_server_answers(""));
        assert!(!x_server_answers(":64999"));
        assert!(x_server_answers("elsewhere:0"), "not asked");
    }

    #[test]
    fn spacing_comes_from_theme_steps() {
        let theme = Theme::brand();
        let style = build_style(&theme);
        let spacing = &style.spacing;
        let gap = theme.space(Space::Sm);
        assert_eq!(spacing.item_spacing.x, gap);
        assert_eq!(spacing.item_spacing.y, gap);
        assert_eq!(spacing.button_padding.x, gap);
        assert_eq!(spacing.button_padding.y, gap);
        assert_eq!(spacing.interact_size.y, Size::Icon.points() + gap * 2.0);
        assert_eq!(spacing.icon_width, Size::Icon.points());
        assert_eq!(spacing.scroll.bar_width, Size::ScrollBar.points());
        assert_eq!(spacing.scroll.bar_inner_margin, gap);
        assert_eq!(spacing.scroll.bar_outer_margin, theme.space(Space::None));
        assert_eq!(spacing.scroll.handle_min_length, Size::ScrollMin.points());
        assert_eq!(
            spacing.text_edit_width,
            Size::EditorMin.points() * 3.0 + gap
        );
    }

    /// egui draws the check and the open/closed arrow at the inner
    /// icon size: a mark, never a gap (`layout.md`).
    #[test]
    fn icon_marks_keep_their_size_at_every_density() {
        for density in [Density::Compact, Density::Normal, Density::Spacious] {
            let theme = Theme::new(Palette::brand(), 14.0, 0.0, density);
            let spacing = build_style(&theme).spacing;
            assert_eq!(spacing.icon_width_inner, Size::IconMark.points());
        }
    }

    #[test]
    fn style_uses_theme_text_sizes() {
        let style = build_style(&Theme::brand());
        assert_eq!(
            style.text_styles[&egui::TextStyle::Body].size,
            Theme::brand().text_size(TextRole::Body)
        );
        assert!(style.visuals.dark_mode);
    }

    #[derive(Default)]
    struct Calls {
        polls: usize,
        frames: usize,
    }

    /// A shown frame, as eframe runs it: the poll, then the drawing.
    fn frame(ctx: &egui::Context, shell: &mut Shell, app: &mut ThemeApp) {
        ctx.run_ui(egui::RawInput::default(), |ui| {
            shell.poll(ui.ctx(), app);
            shell.show(ui, app);
        })
        .drop_without_applying_deltas();
    }

    struct ThemeApp {
        calls: Calls,
        theme: Theme,
        jobs: crate::Jobs,
        cx: crate::view::FrameCx,
    }

    struct EmptyRoot;

    impl View for EmptyRoot {
        fn show(&mut self, _cx: &mut ShowCx<'_>) {}
    }

    impl App for ThemeApp {
        type Root<'a> = EmptyRoot;

        fn poll(&mut self) {
            self.calls.polls += 1;
        }

        fn frame(&mut self) -> crate::view::Frame<'_, Self::Root<'_>> {
            self.calls.frames += 1;
            crate::view::Frame {
                root: EmptyRoot,
                cx: &self.cx,
                theme: self.theme,
            }
        }

        fn apply(&mut self, _intents: Vec<crate::Intent>) {}

        fn jobs(&self) -> &crate::Jobs {
            &self.jobs
        }
    }

    /// The app's theme installs at startup and reinstalls when the
    /// app's frame carries a different one (a settings change).
    #[test]
    fn theme_change_reinstalls_on_the_next_frame() {
        use std::sync::Arc;

        use sqyre_theme::{Color, BRAND_GOLD};

        let ctx = egui::Context::default();
        let mut app = ThemeApp {
            calls: Calls::default(),
            theme: Theme::brand(),
            jobs: crate::Jobs::new(),
            cx: crate::view::FrameCx::new(
                Arc::new(crate::Services::unavailable()),
                Arc::new(parking_lot::Mutex::new(crate::Problems::new())),
                Arc::new(crate::RefOptions::default()),
            ),
        };
        let mut shell = Shell::default();
        frame(&ctx, &mut shell, &mut app);
        let gold = ctx.global_style().visuals.hyperlink_color;
        assert_eq!(gold, to_egui_color(BRAND_GOLD));

        app.theme = Theme::with_accent(Color::rgb(255, 0, 0));
        frame(&ctx, &mut shell, &mut app);
        let red = ctx.global_style().visuals.hyperlink_color;
        assert_eq!(red, to_egui_color(Color::rgb(255, 0, 0)));
        assert_ne!(gold, red);
    }

    /// Zoom, the monospace font and the window's title bar follow the look.
    #[test]
    fn zoom_font_and_title_bar_follow_the_look() {
        let first = |mono| build_fonts(mono).families[&egui::FontFamily::Proportional][0].clone();
        assert_eq!(
            (first(false).as_str(), first(true).as_str()),
            ("Ubuntu-Light", "Hack")
        );

        let ctx = egui::Context::default();
        let bare = sqyre_theme::WindowLook {
            border: false,
            decorations: false,
        };
        let mut app = ThemeApp {
            calls: Calls::default(),
            theme: Theme::brand().with_zoom(1.5).with_window(bare),
            jobs: crate::Jobs::new(),
            cx: crate::view::FrameCx::new(
                std::sync::Arc::new(crate::Services::unavailable()),
                std::sync::Arc::new(parking_lot::Mutex::new(crate::Problems::new())),
                std::sync::Arc::new(crate::RefOptions::default()),
            ),
        };
        let mut shell = Shell::default();
        let mut title_bar = |app: &mut ThemeApp| {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| shell.show(ui, app));
            let root = output.viewport_output.remove(&egui::ViewportId::ROOT);
            output.drop_without_applying_deltas();
            root.into_iter()
                .flat_map(|root| root.commands)
                .find_map(|command| match command {
                    egui::ViewportCommand::Decorations(on) => Some(on),
                    _ => None,
                })
        };
        assert_eq!(title_bar(&mut app), Some(false));
        assert_eq!(title_bar(&mut app), None, "asked once");
        app.theme = Theme::brand();
        assert_eq!(title_bar(&mut app), Some(true));
        drop(title_bar);
        app.theme = Theme::brand().with_zoom(1.5);
        frame(&ctx, &mut shell, &mut app);
        frame(&ctx, &mut shell, &mut app);
        assert_eq!(ctx.zoom_factor(), 1.5);
    }

    /// A tray-hidden window unmaps (the shell's hidden state follows
    /// the app's), a quit request is taken once, and showing the
    /// window again remaps it.
    #[test]
    fn tray_hidden_unmaps_and_quit_is_taken_once() {
        let ctx = egui::Context::default();
        let mut app = ThemeApp {
            calls: Calls::default(),
            theme: Theme::brand(),
            jobs: crate::Jobs::new(),
            cx: crate::view::FrameCx::new(
                std::sync::Arc::new(crate::Services::unavailable()),
                std::sync::Arc::new(parking_lot::Mutex::new(crate::Problems::new())),
                std::sync::Arc::new(crate::RefOptions::default()),
            ),
        };
        app.cx.set_tray_hidden(true);
        app.cx.request_quit();
        let mut shell = Shell::default();
        frame(&ctx, &mut shell, &mut app);
        assert!(shell.window_hidden, "tray-hidden unmaps the window");
        assert!(shell.tray_hidden, "the shell remembers the tray state");
        assert!(
            !crate::ViewCx::take_quit_request(&app.cx),
            "the shell took the quit request"
        );
        app.cx.set_tray_hidden(false);
        frame(&ctx, &mut shell, &mut app);
        assert!(!shell.window_hidden, "showing from the tray remaps it");
        assert!(!shell.tray_hidden);
    }

    /// Closing the window ends the app, unless it has something to ask:
    /// then the window stays, the app hears of it, and its own quit ends it.
    #[test]
    fn a_closed_window_stays_while_the_app_has_something_to_ask() {
        let ctx = egui::Context::default();
        let mut app = ThemeApp {
            calls: Calls::default(),
            theme: Theme::brand(),
            jobs: crate::Jobs::new(),
            cx: crate::view::FrameCx::new(
                std::sync::Arc::new(crate::Services::unavailable()),
                std::sync::Arc::new(parking_lot::Mutex::new(crate::Problems::new())),
                std::sync::Arc::new(crate::RefOptions::default()),
            ),
        };
        let mut shell = Shell::default();
        let mut close = |app: &mut ThemeApp| {
            let mut input = egui::RawInput::default();
            let root = input.viewports.entry(egui::ViewportId::ROOT).or_default();
            root.events.push(egui::ViewportEvent::Close);
            let mut output = ctx.run_ui(input, |ui| shell.show(ui, app));
            let root = output.viewport_output.remove(&egui::ViewportId::ROOT);
            output.drop_without_applying_deltas();
            root.is_some_and(|root| {
                let stays = egui::ViewportCommand::CancelClose;
                root.commands.contains(&stays)
            })
        };
        assert!(!close(&mut app), "nothing to ask: it closes");
        assert!(!app.cx.take_closed());
        app.cx.set_ask_before_close(true);
        assert!(close(&mut app), "it stays");
        assert!(app.cx.take_closed(), "and the app is told");
        app.cx.request_quit();
        close(&mut app);
        assert!(!close(&mut app), "the app's own quit is not held up");
    }

    /// eframe draws nothing for a minimized window: the app is still
    /// polled, and what it asks of its window still happens.
    #[test]
    fn a_minimized_window_still_polls_the_app_and_does_what_it_asks() {
        let ctx = egui::Context::default();
        let mut app = ThemeApp {
            calls: Calls::default(),
            theme: Theme::brand(),
            jobs: crate::Jobs::new(),
            cx: crate::view::FrameCx::new(
                std::sync::Arc::new(crate::Services::unavailable()),
                std::sync::Arc::new(parking_lot::Mutex::new(crate::Problems::new())),
                std::sync::Arc::new(crate::RefOptions::default()),
            ),
        };
        let mut shell = Shell::default();
        frame(&ctx, &mut shell, &mut app);
        assert_eq!((app.calls.polls, app.calls.frames), (1, 1), "drawn once");
        let mut input = egui::RawInput::default();
        input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .minimized = Some(true);
        app.cx.request_focus();
        let output = ctx.run_logic(&input, |ctx| shell.poll(ctx, &mut app));
        assert_eq!(app.calls.polls, 2);
        assert_eq!(
            output.viewport_commands.get(&egui::ViewportId::ROOT),
            Some(&vec![
                egui::ViewportCommand::Minimized(false),
                egui::ViewportCommand::Focus
            ])
        );
    }

    #[test]
    fn fonts_include_phosphor_families() {
        let fonts = build_fonts(false);
        assert!(fonts.font_data.contains_key(PHOSPHOR_FAMILY));
        assert!(fonts.font_data.contains_key(PHOSPHOR_FILL_FAMILY));
    }
}
