//! The eframe shell glue: builds the one `egui::Style` and font
//! definitions from theme data (decision 1), drives frames, and
//! applies intents after each frame. The theme names no egui type;
//! this module is where theme values become egui objects.

use sqyre_theme::{
    Color, Line, Size, Space, TextRole, Theme, PHOSPHOR_FAMILY, PHOSPHOR_FILL_FAMILY,
};

use crate::intent::Intent;
use crate::path::Path;
use crate::view::{App, ShowCx, View};
use crate::PlaceRef;

/// What `run` needs from the app binary: window title/id/size. The
/// look is the app's, carried per frame ([`Frame::theme`]).
pub struct ShellOptions {
    pub title: String,
    pub app_id: &'static str,
    pub size: [f32; 2],
    /// The AppImage the app runs from, when it does: what its desktop
    /// entry starts.
    pub appimage: Option<std::path::PathBuf>,
    /// Told the main window's X11 id, when it has one.
    pub on_x11_window: Option<fn(u64)>,
    /// Asked each frame which edges of the window the system draws
    /// over, where it draws over any.
    pub covered_edges: Option<fn() -> CoveredEdges>,
    /// Told when the window has closed for good and the app is dropped.
    pub on_closed: Option<fn()>,
}

/// How far the system's own bars, the on-screen keyboard and the
/// display's cutouts reach into the window from each edge, in physical
/// pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CoveredEdges {
    pub left: u16,
    pub top: u16,
    pub right: u16,
    pub bottom: u16,
}

impl CoveredEdges {
    fn safe_area(self, pixels_per_point: f32) -> egui::SafeAreaInsets {
        let points = |pixels| f32::from(pixels) / pixels_per_point;
        egui::SafeAreaInsets(egui::epaint::MarginF32 {
            left: points(self.left),
            right: points(self.right),
            top: points(self.top),
            bottom: points(self.bottom),
        })
    }
}

impl Default for ShellOptions {
    fn default() -> Self {
        Self {
            title: "Sqyre".to_string(),
            app_id: sqyre_domain::APP_ID,
            size: [960.0, 640.0],
            appimage: None,
            on_x11_window: None,
            covered_edges: None,
            on_closed: None,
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
    // egui's own word for the stripe behind every other row.
    v.faint_bg_color = c(p.row_stripe);
    v.selection.bg_fill = c(p.accent_selected);
    v.selection.stroke = egui::Stroke::new(Line::Hairline.width(), c(p.brand_cream));
    v.widgets.noninteractive.bg_stroke =
        egui::Stroke::new(Line::Hairline.width(), c(p.accent_line));
    v.widgets.noninteractive.fg_stroke.color = c(p.text_muted);
    v.widgets.hovered.bg_stroke = egui::Stroke::new(Line::Hairline.width(), c(p.parts.selection));
    v.widgets.hovered.weak_bg_fill = c(p.accent_tint);
    v.widgets.hovered.bg_fill = c(p.accent_hover);
    v.widgets.active.bg_stroke = egui::Stroke::new(Line::Hairline.width(), c(p.parts.selection));
    v.widgets.active.weak_bg_fill = c(p.accent_pressed);
    v.widgets.open.bg_stroke = egui::Stroke::new(Line::Hairline.width(), c(p.accent_line));
    v.window_stroke = egui::Stroke::new(Line::Hairline.width(), c(p.parts.window_border));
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
    let mut style = build_style(theme);
    if ctx.os() == egui::os::OperatingSystem::Android {
        // A finger is less exact than a pointer: a press between two
        // buttons is the nearer one's (`layout.md`).
        style.interaction.interact_radius = Size::IconMark.points();
    }
    ctx.set_global_style(style);
}

/// What the shell remembers between frames.
#[derive(Default)]
pub(crate) struct Shell {
    installed: Option<Theme>,
    /// The font emojis are drawn with.
    emoji_font: Option<crate::EmojiFont>,
    frames: u32,
    textures: crate::widgets::texture::TextureStore,
    /// The app id the desktop entry is written under. Empty in tests,
    /// which write no desktop files.
    #[cfg(target_os = "linux")]
    app_id: String,
    /// The colour the window and desktop icons last took.
    icon_accent: Option<Color>,
    window_hidden: bool,
    /// The tray-hidden state the previous frame left, for the
    /// focus-on-remap below.
    tray_hidden: bool,
    /// The app asked to quit: its close is not the user's.
    quitting: bool,
    /// The places that what was under the pointer last frame names.
    pointed_at: Vec<PlaceRef>,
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
            {
                let frame = app.frame();
                self.follow_os_icons(ctx, frame.theme.palette().parts.window_icon);
                self.follow_window(ctx, frame.cx);
            }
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
            self.follow_os_icons(ui.ctx(), theme.palette().parts.window_icon);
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
            self.follow_emoji_font(ui.ctx(), cx.emoji_font());
            self.follow_window(ui.ctx(), cx);
            if !self.window_hidden {
                crate::layout::clear_of_covered_edges(ui, |ui| {
                    root.show(&mut ShowCx::new(
                        ui,
                        Path::root(),
                        cx,
                        &mut intents,
                        &theme,
                        &mut self.textures,
                    ));
                });
                crate::window_frame::show(ui.ctx(), &theme);
            }
        }
        let pointed_at = intents.iter().filter_map(|intent| match intent {
            Intent::Preview(place) => Some(place.clone()),
            _ => None,
        });
        // The app marks them on the desktop at the next poll.
        crate::repaint::track_hover(ui.ctx(), &mut self.pointed_at, pointed_at.collect());
        if !intents.is_empty() {
            app.apply(intents);
        }
    }

    fn follow_emoji_font(&mut self, ctx: &egui::Context, font: Option<&crate::EmojiFont>) {
        let same = match (&self.emoji_font, font) {
            (None, None) => true,
            (Some(was), Some(is)) => was.is(is),
            (None, Some(_)) | (Some(_), None) => false,
        };
        if !same {
            crate::emoji::draw_with(ctx, font);
            self.emoji_font = font.cloned();
        }
    }

    /// Keep the window icon, and on Linux the desktop icon, in `accent`.
    fn follow_os_icons(&mut self, ctx: &egui::Context, accent: Color) {
        if self.icon_accent == Some(accent) {
            return;
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Icon(Some(std::sync::Arc::new(
            window_icon(accent),
        ))));
        #[cfg(target_os = "linux")]
        if !self.app_id.is_empty() {
            crate::desktop_entry::refresh_icon(&self.app_id, accent);
        }
        self.icon_accent = Some(accent);
    }

    /// Do what the app asks of its window: hide or show it, focus it,
    /// close it.
    fn follow_window(&mut self, ctx: &egui::Context, cx: &crate::FrameCx) {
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
        cx.set_window_focused(!now_hidden && ctx.input(|i| i.focused));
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
    covered_edges: Option<fn() -> CoveredEdges>,
    /// Last, so it drops after the app.
    _closed: Closed,
}

/// Tells on drop that the window has closed for good.
#[derive(Default)]
struct Closed(Option<fn()>);

impl Drop for Closed {
    fn drop(&mut self) {
        if let Some(tell) = self.0 {
            tell();
        }
    }
}

/// On drop, not in eframe's `on_exit`, whose arguments differ with the
/// renderers built in. eframe drops the app before `run` returns.
impl<A: App> Drop for ShellApp<A> {
    fn drop(&mut self) {
        self.app.exit();
    }
}

impl<A: App + 'static> eframe::App for ShellApp<A> {
    /// egui is told of covered edges by its own window layer only on iOS.
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if let Some(covered_edges) = self.covered_edges {
            let native = raw_input.viewport().native_pixels_per_point.unwrap_or(1.0);
            let safe_area = covered_edges().safe_area(native * ctx.zoom_factor());
            raw_input.safe_area_insets = Some(safe_area);
        }
    }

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
                covered_edges: options.covered_edges,
                _closed: Closed(options.on_closed),
            }))
        }),
    )?;
    Ok(())
}

/// The native window icon (title bar, taskbar, Alt-Tab) from the
/// brand SVG, at the old app's 256px.
fn window_icon(accent: Color) -> egui::IconData {
    match sqyre_theme::app_icon::app_icon_rgba(256, accent) {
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
        sqyre_ports::diag::note(
            sqyre_domain::LogType::Application,
            "ui: DISPLAY names no X server; the window uses Wayland",
        );
        return None;
    }
    sqyre_ports::diag::note(
        sqyre_domain::LogType::Application,
        "ui: the window uses X11",
    );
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
    crate::desktop_entry::install(options.app_id, &options.title, options.appimage);
    let viewport = egui::ViewportBuilder::default()
        .with_inner_size([options.size[0], options.size[1]])
        .with_title(&options.title)
        .with_app_id(options.app_id)
        .with_icon(window_icon(sqyre_theme::BRAND_GOLD))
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
                shell: Shell {
                    #[cfg(target_os = "linux")]
                    app_id: options.app_id.to_string(),
                    ..Shell::default()
                },
                covered_edges: options.covered_edges,
                _closed: Closed(options.on_closed),
            }))
        }),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test::tests::TestApp;
    use sqyre_theme::{Density, Palette};

    #[test]
    fn window_icon_rasterizes() {
        let icon = window_icon(sqyre_theme::BRAND_GOLD);
        assert!(icon.width > 0 && icon.height > 0);
        assert_eq!(icon.rgba.len(), (icon.width * icon.height * 4) as usize);
    }

    /// The window icon's S and outline take the accent.
    #[test]
    fn the_window_icon_follows_the_accent() {
        let gold = window_icon(sqyre_theme::BRAND_GOLD);
        let blue = window_icon(Color::rgb(40, 90, 230));
        assert_eq!((gold.width, gold.height), (blue.width, blue.height));
        assert_ne!(gold.rgba, blue.rgba);
        let (drawn, _, _) =
            sqyre_theme::app_icon::app_icon_rgba(256, Color::rgb(40, 90, 230)).expect("blue icon");
        assert_eq!(blue.rgba, drawn);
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
        assert_eq!(spacing.window_margin, egui::Margin::same(gap as i8));
        assert_eq!(spacing.menu_margin, egui::Margin::same(gap as i8));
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

    /// A shown frame, as eframe runs it: the poll, then the drawing.
    fn frame(ctx: &egui::Context, shell: &mut Shell, app: &mut TestApp<EmptyRoot>) {
        ctx.run_ui(egui::RawInput::default(), |ui| {
            shell.poll(ui.ctx(), app);
            shell.show(ui, app);
        })
        .drop_without_applying_deltas();
    }

    struct EmptyRoot;

    impl View for EmptyRoot {
        fn show(&mut self, _cx: &mut ShowCx<'_>) {}
    }

    /// The app's theme installs at startup and reinstalls when the
    /// app's frame carries a different one (a settings change).
    #[test]
    fn theme_change_reinstalls_on_the_next_frame() {
        use sqyre_theme::{Color, BRAND_GOLD};

        let ctx = egui::Context::default();
        let mut app = TestApp::new(EmptyRoot);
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
        let mut app = TestApp::new(EmptyRoot);
        app.theme = Theme::brand().with_zoom(1.5).with_window(bare);
        let mut shell = Shell::default();
        let mut title_bar = |app: &mut TestApp<EmptyRoot>| {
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
        let mut app = TestApp::new(EmptyRoot);
        app.cx.set_tray_hidden(true);
        app.cx.request_quit();
        let mut shell = Shell::default();
        frame(&ctx, &mut shell, &mut app);
        assert!(shell.window_hidden, "tray-hidden unmaps the window");
        assert!(shell.tray_hidden, "the shell remembers the tray state");
        assert!(
            !app.cx.take_quit_request(),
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
        let mut app = TestApp::new(EmptyRoot);
        let mut shell = Shell::default();
        let mut close = |app: &mut TestApp<EmptyRoot>| {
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
        let mut app = TestApp::new(EmptyRoot);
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

    /// A page's toolbar and three panels, each with a line of text.
    struct PanelsRoot;

    impl View for PanelsRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            use crate::intent::Room;
            use crate::path::Segment;
            cx.place(
                Room::Toolbar,
                Segment::Named("toolbar"),
                &mut TextLine("toolbar"),
            );
            cx.bar(Segment::Named("left"), &mut TextLine("left"));
            cx.side(Segment::Named("right"), &mut TextLine("right"));
            cx.place(
                Room::Center,
                Segment::Named("center"),
                &mut TextLine("center"),
            );
        }
    }

    struct TextLine(&'static str);

    impl crate::view::SideView for TextLine {
        fn strip(&self) -> crate::view::StripPicture {
            crate::test::tests::test_strip()
        }
    }

    impl View for TextLine {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.text(self.0);
        }
    }

    const WINDOW: egui::Rect = egui::Rect {
        min: egui::Pos2::ZERO,
        max: egui::pos2(800.0, 600.0),
    };

    /// What a page paints in a [`WINDOW`] with those covered edges, at
    /// two and a half pixels per point: the screen's two, zoomed.
    fn painted(covered_edges: Option<fn() -> CoveredEdges>) -> Vec<egui::epaint::ClippedShape> {
        use eframe::App as _;

        let mut app = TestApp::new(PanelsRoot);
        app.theme = Theme::brand().with_zoom(1.25);
        let mut shell_app = ShellApp {
            app,
            shell: Shell::default(),
            covered_edges,
            _closed: Closed::default(),
        };
        let ctx = egui::Context::default();
        let mut shapes = Vec::new();
        for _ in 0..4 {
            let mut input = egui::RawInput {
                screen_rect: Some(WINDOW),
                ..Default::default()
            };
            let root = input.viewports.entry(egui::ViewportId::ROOT).or_default();
            root.native_pixels_per_point = Some(2.0);
            shell_app.raw_input_hook(&ctx, &mut input);
            let output = ctx.run_ui(input, |ui| {
                let ShellApp { app, shell, .. } = &mut shell_app;
                shell.show(ui, app);
            });
            shapes.clone_from(&output.shapes);
            output.drop_without_applying_deltas();
        }
        shapes.retain(|clipped| clipped.shape != egui::Shape::Noop);
        shapes
    }

    /// Android draws its bars over the window: the page keeps clear of
    /// them, and its background reaches under them (`layout.md`).
    #[test]
    fn a_page_keeps_clear_of_the_edges_the_system_covers() {
        let shapes = painted(Some(|| CoveredEdges {
            left: 50,
            top: 100,
            right: 25,
            bottom: 75,
        }));
        let [background, page @ ..] = shapes.as_slice() else {
            panic!("nothing painted");
        };
        let fill = build_visuals(&Theme::brand()).panel_fill;
        assert_eq!(
            background.shape,
            egui::Shape::rect_filled(WINDOW, egui::CornerRadius::ZERO, fill)
        );
        assert_eq!(background.clip_rect, WINDOW);

        let clear = egui::Rect::from_min_max(egui::pos2(20.0, 40.0), egui::pos2(790.0, 570.0));
        let shown = page.iter().fold(egui::Rect::NOTHING, |shown, clipped| {
            let bounds = clipped.shape.visual_bounding_rect();
            shown.union(bounds.intersect(clipped.clip_rect))
        });
        // A panel's line stands half on either side of its edge.
        assert!(
            shown.contains_rect(clear) && clear.expand(1.0).contains_rect(shown),
            "the page fills what is clear: {shown:?}"
        );
    }

    /// More rows than [`WINDOW`] shows, and among them the editors.
    struct EditorsRoot {
        name: String,
        count: i64,
        notes: String,
    }

    impl View for EditorsRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            use crate::intent::Room;
            use crate::path::Segment;
            cx.place(Room::Center, Segment::Named("form"), &mut EditorRows(self));
        }
    }

    const COUNT: sqyre_domain::FieldId<sqyre_domain::WaitTilFoundConfig> =
        sqyre_domain::WaitTilFoundConfig::MAX_ITERATIONS;

    struct EditorRows<'a>(&'a mut EditorsRoot);

    impl View for EditorRows<'_> {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            cx.scroll_vertical(|cx| {
                let filler = |cx: &mut ShowCx<'_>| (0..16).for_each(|_| cx.text("row"));
                filler(cx);
                cx.name_edit("Name", "", &mut self.0.name, false);
                crate::widgets::number(cx, &COUNT, &mut self.0.count, None);
                cx.multiline_edit("Notes", &mut self.0.notes, 3);
            });
        }
    }

    /// One frame of `shell_app` in a window of `size` with those covered
    /// edges.
    fn covered_frame<V: View + 'static>(
        shell_app: &mut ShellApp<TestApp<V>>,
        ctx: &egui::Context,
        size: [f32; 2],
        covered_edges: fn() -> CoveredEdges,
        events: Vec<egui::Event>,
    ) -> egui::PlatformOutput {
        use eframe::App as _;

        shell_app.covered_edges = Some(covered_edges);
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size.into())),
            events,
            ..Default::default()
        };
        shell_app.raw_input_hook(ctx, &mut input);
        let output = ctx.run_ui(input, |ui| {
            let ShellApp { app, shell, .. } = shell_app;
            shell.show(ui, app);
        });
        let platform = output.platform_output.clone();
        output.drop_without_applying_deltas();
        platform
    }

    /// The events of the two frames of a click at `at`.
    fn click(at: egui::Pos2) -> [Vec<egui::Event>; 2] {
        [true, false].map(|pressed| {
            let press = egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            vec![egui::Event::PointerMoved(at), press]
        })
    }

    /// Android's keyboard opens after the tap that focuses an editor.
    /// The editor scrolls clear of it, keeps the focus, and is reported
    /// all the while (`layout.md`).
    #[test]
    fn an_editor_stays_in_view_when_the_keyboard_covers_it() {
        // Upright, the page gives way to the keyboard; wide, it slides up.
        for size in [[560.0, 600.0], [800.0, 600.0]] {
            editors_stay_in_view(size);
        }
    }

    fn editors_stay_in_view(size: [f32; 2]) {
        let mut shell_app = ShellApp {
            app: TestApp::new(EditorsRoot {
                name: "name".to_string(),
                count: 7,
                notes: "line\n".repeat(8),
            }),
            shell: Shell::default(),
            covered_edges: Some(CoveredEdges::default),
            _closed: Closed::default(),
        };
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut frame = |covered, events: Vec<egui::Event>| {
            covered_frame(&mut shell_app, &ctx, size, covered, events)
        };
        let keyboard: fn() -> CoveredEdges = || CoveredEdges {
            bottom: 400,
            ..CoveredEdges::default()
        };
        // Leaves less room than the notes are tall.
        let tall_keyboard: fn() -> CoveredEdges = || CoveredEdges {
            bottom: 550,
            ..CoveredEdges::default()
        };
        let editors = ["Name", COUNT.label, "Notes"];
        let keyboards = [keyboard, tall_keyboard];
        for (label, keyboard) in keyboards.iter().flat_map(|k| editors.map(|e| (e, *k))) {
            let clear = egui::Rect::from_min_max(
                WINDOW.min,
                egui::pos2(size[0], size[1] - f32::from(keyboard().bottom)),
            );
            let mut shown = egui::PlatformOutput::default();
            for _ in 0..4 {
                shown = frame(CoveredEdges::default, Vec::new());
            }
            let nodes = shown.accesskit_update.expect("a tree").nodes;
            let bounds = nodes
                .iter()
                .filter(|(_, node)| {
                    use egui::accesskit::Role;
                    let editor = [Role::TextInput, Role::MultilineTextInput, Role::SpinButton];
                    node.label() == Some(label) && editor.contains(&node.role())
                })
                .find_map(|(_, node)| node.bounds())
                .unwrap_or_else(|| panic!("no editor {label}"));
            let at = egui::pos2(
                (bounds.x0 + bounds.x1) as f32 / 2.0,
                (bounds.y0 + bounds.y1) as f32 / 2.0,
            );
            assert!(at.y > clear.bottom(), "{label} is where the keyboard opens");
            for events in click(at) {
                frame(CoveredEdges::default, events);
            }
            let before = frame(CoveredEdges::default, Vec::new()).ime;
            let typed_in = ctx.memory(|memory| memory.focused());
            assert!(typed_in.is_some(), "{label} is typed in");

            // As long as the scroll takes. A frame that reports no editor
            // closes the keyboard.
            let mut settled = |covered| {
                let shown: Option<Vec<_>> =
                    (0..60).map(|_| frame(covered, Vec::new()).ime).collect();
                let shown = shown.unwrap_or_else(|| panic!("{label} keeps the keyboard open"));
                assert_eq!(ctx.memory(|memory| memory.focused()), typed_in);
                shown.last().copied()
            };
            let above = settled(keyboard).expect("frames");
            let seen = if above.rect.height() > clear.height() {
                above.cursor_rect
            } else {
                above.rect
            };
            assert!(clear.contains_rect(seen), "{label} is covered: {above:?}");
            assert_eq!(settled(CoveredEdges::default), before, "{label} is back");
            ctx.memory_mut(|memory| memory.stop_text_input());
        }
    }

    /// The editors under a toolbar and over a foot.
    struct TypingRoot(EditorsRoot);

    impl View for TypingRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            use crate::intent::Room;
            use crate::path::Segment;
            let toolbar = &mut TextLine("toolbar");
            cx.place(Room::Toolbar, Segment::Named("toolbar"), toolbar);
            cx.place(Room::Center, Segment::Named("form"), &mut Typing(self));
        }
    }

    struct Typing<'a>(&'a mut TypingRoot);

    impl View for Typing<'_> {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            use crate::path::Segment;
            cx.panel_foot(Segment::Field("foot"), |cx| cx.text("foot"));
            EditorRows(&mut self.0 .0).show(cx);
        }
    }

    /// A phone held sideways has no room for the page above its keyboard,
    /// so the page slides up to what is typed in, and only then
    /// (`layout.md`).
    #[test]
    fn the_page_slides_up_to_what_is_typed_in_when_the_keyboard_leaves_no_room() {
        let keyboard: fn() -> CoveredEdges = || CoveredEdges {
            bottom: 250,
            ..CoveredEdges::default()
        };
        let bar: fn() -> CoveredEdges = || CoveredEdges {
            bottom: 48,
            ..CoveredEdges::default()
        };
        for (size, covered, slides) in [
            ([800.0, 400.0], keyboard, true),
            ([800.0, 400.0], bar, false),
            ([560.0, 600.0], keyboard, false),
        ] {
            let mut shell_app = ShellApp {
                app: TestApp::new(TypingRoot(EditorsRoot {
                    name: "name".to_string(),
                    count: 7,
                    notes: String::new(),
                })),
                shell: Shell::default(),
                covered_edges: None,
                _closed: Closed::default(),
            };
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            // The toolbar's top and the editor, a second after `events`.
            let mut after = |covered, events: Vec<egui::Event>| {
                covered_frame(&mut shell_app, &ctx, size, covered, events);
                let settled =
                    (0..60).map(|_| covered_frame(&mut shell_app, &ctx, size, covered, vec![]));
                let shown = settled.last().expect("frames");
                let nodes = shown.accesskit_update.expect("a tree").nodes;
                let top = |text| {
                    nodes
                        .iter()
                        .find(|(_, node)| node.value().or(node.label()) == Some(text))
                        .and_then(|(_, node)| node.bounds())
                        .unwrap_or_else(|| panic!("no {text}"))
                        .y0 as f32
                };
                assert!(top("foot") > top("toolbar"), "both bars show");
                (top("toolbar"), shown.ime.map(|editor| editor.rect))
            };
            let key = |key| egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            };
            let before = after(CoveredEdges::default, vec![key(egui::Key::Tab)]);
            let clear = size[1] - f32::from(covered().bottom);
            let (toolbar, editor) = after(covered, Vec::new());
            let editor = editor.expect("still typed in");
            assert!(editor.bottom() <= clear, "{size:?}: {editor:?}");
            assert_eq!(toolbar < before.0, slides, "{size:?}: at {toolbar}");
            if slides {
                // A finger on a name scrolls the form, and the page does
                // not follow.
                let at = egui::pos2(40.0, 100.0);
                let press = |pressed| egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };
                let to = at + egui::vec2(0.0, -60.0);
                after(covered, vec![egui::Event::PointerMoved(at), press(true)]);
                let (rests, moved) = after(covered, vec![egui::Event::PointerMoved(to)]);
                assert_eq!(rests, toolbar);
                assert_ne!(moved, Some(editor), "the form scrolled");
                after(covered, vec![press(false), egui::Event::PointerGone]);
                // Typing shows the editor again.
                let (_, shown) = after(covered, vec![key(egui::Key::End)]);
                assert!(shown.expect("still typed in").bottom() <= clear);
            }
            let (back, _) = after(CoveredEdges::default, Vec::new());
            assert_eq!(back, before.0, "the toolbar is back");
        }
    }

    /// A macro's YAML under a toolbar and over a foot.
    struct YamlRoot(String);

    impl View for YamlRoot {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            use crate::intent::Room;
            use crate::path::Segment;
            let toolbar = &mut TextLine("toolbar");
            cx.place(Room::Toolbar, Segment::Named("toolbar"), toolbar);
            let text = &mut YamlBox(&mut self.0);
            cx.place(Room::Center, Segment::Named("yaml"), text);
        }
    }

    struct YamlBox<'a>(&'a mut String);

    impl View for YamlBox<'_> {
        fn show(&mut self, cx: &mut ShowCx<'_>) {
            use crate::path::Segment;
            cx.panel_foot(Segment::Field("foot"), |cx| cx.text("foot"));
            cx.yaml_edit("YAML", self.0, &Path::root());
        }
    }

    /// Whoever waits for the end of the window may end the process, so the
    /// app is dropped, and has saved, before it is told.
    #[test]
    fn the_end_of_the_window_is_told_after_the_app_is_dropped() {
        static ENDED: parking_lot::Mutex<Vec<&str>> = parking_lot::Mutex::new(Vec::new());
        struct Root;
        impl View for Root {
            fn show(&mut self, _cx: &mut ShowCx<'_>) {}
        }
        impl Drop for Root {
            fn drop(&mut self) {
                ENDED.lock().push("app");
            }
        }
        drop(ShellApp {
            app: TestApp::new(Root),
            shell: Shell::default(),
            covered_edges: None,
            _closed: Closed(Some(|| ENDED.lock().push("told"))),
        });
        assert_eq!(*ENDED.lock(), ["app", "told"]);
    }

    /// The box that fills its page shows what is typed over the keyboard of
    /// a phone, held upright and sideways (`layout.md`).
    #[test]
    fn a_box_that_fills_the_page_shows_what_is_typed_over_a_keyboard() {
        let keyboard: fn() -> CoveredEdges = || CoveredEdges {
            bottom: 250,
            ..CoveredEdges::default()
        };
        let cases = [[411.0, 700.0], [800.0, 400.0]].map(|size| [(size, true), (size, false)]);
        for (size, line_wrap) in cases.into_iter().flatten() {
            let mut app = TestApp::new(YamlRoot("name: Farm\n".repeat(80)));
            app.theme = app.theme.with_line_wrap(line_wrap);
            let mut shell_app = ShellApp {
                app,
                shell: Shell::default(),
                covered_edges: None,
                _closed: Closed::default(),
            };
            let ctx = egui::Context::default();
            let mut frame =
                |covered, events| covered_frame(&mut shell_app, &ctx, size, covered, events);
            for _ in 0..4 {
                frame(CoveredEdges::default, Vec::new());
            }
            let at = egui::pos2(size[0] / 2.0, 300.0);
            for events in click(at) {
                frame(CoveredEdges::default, events);
            }
            let clear = egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(size[0], size[1] - f32::from(keyboard().bottom)),
            );
            let mut typed = |events: Vec<egui::Event>| {
                frame(keyboard, events);
                let shown: Option<Vec<_>> =
                    (0..60).map(|_| frame(keyboard, Vec::new()).ime).collect();
                let shown = shown.expect("it keeps the keyboard");
                let cursor = shown.last().expect("frames").cursor_rect;
                assert!(clear.contains_rect(cursor), "{size:?}: {cursor:?}");
            };
            typed(Vec::new());
            typed(vec![egui::Event::Text("tag, ".repeat(60))]);
            typed(vec![egui::Event::Text("\n".repeat(30))]);
        }
    }

    #[test]
    fn a_window_with_no_covered_edges_is_painted_as_before() {
        assert_eq!(painted(Some(CoveredEdges::default)), painted(None));
        assert!(!painted(None).is_empty());
    }

    #[test]
    fn fonts_include_phosphor_families() {
        let fonts = build_fonts(false);
        assert!(fonts.font_data.contains_key(PHOSPHOR_FAMILY));
        assert!(fonts.font_data.contains_key(PHOSPHOR_FILL_FAMILY));
    }
}
