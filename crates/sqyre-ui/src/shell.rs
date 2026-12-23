//! The eframe shell glue: builds the one `egui::Style` and font
//! definitions from theme data (decision 1), drives frames, and
//! applies intents after each frame. The theme names no egui type;
//! this module is where theme values become egui objects.

use sqyre_theme::{Line, Size, Space, TextRole, Theme, PHOSPHOR_FAMILY, PHOSPHOR_FILL_FAMILY};

use crate::path::Path;
use crate::view::{App, ShowCx, View};

#[cfg(target_os = "linux")]
use std::path::{Path as FsPath, PathBuf};

/// What `run` needs from the app binary: window title/id/size. The
/// look is the app's, carried per frame ([`Frame::theme`]).
pub struct ShellOptions {
    pub title: String,
    pub app_id: &'static str,
    pub size: [f32; 2],
}

impl Default for ShellOptions {
    fn default() -> Self {
        Self {
            title: "Sqyre".to_string(),
            app_id: "com.sqyre.app",
            size: [960.0, 640.0],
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

fn build_fonts() -> egui::FontDefinitions {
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
    // symbols are available (today's standard-family placement).
    if let Some(prop) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        if !prop.iter().any(|n| n == "Hack") {
            let insert_at = prop
                .iter()
                .position(|n| n == "Ubuntu-Light")
                .map_or(0, |i| i + 1);
            prop.insert(insert_at, "Hack".to_owned());
        }
    }
    fonts
}

pub(crate) fn install(ctx: &egui::Context, theme: &Theme) {
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, build_visuals(theme));
    ctx.set_fonts(build_fonts());
    ctx.set_global_style(build_style(theme));
}

/// One frame: install the look when the app's theme changes, show
/// the root, apply intents.
pub(crate) fn run_frame<A: App>(
    ui: &mut egui::Ui,
    app: &mut A,
    installed: &mut Option<Theme>,
    frames: &mut u32,
    textures: &mut crate::widgets::texture::TextureStore,
    window_hidden: &mut bool,
    tray_hidden: &mut bool,
) {
    // egui panel rects settle over the first frames (the centre
    // panel's rect comes from the previous frame's panel widths);
    // request a few extra frames so the layout the user sees is the
    // settled one, not the first frame's overlap.
    if *frames < 3 {
        crate::Repaint::Tick.apply(ui.ctx());
    }
    *frames += 1;
    let mut intents = Vec::new();
    {
        let crate::view::Frame {
            root,
            cx,
            jobs,
            theme,
        } = app.frame();
        if *installed != Some(theme) {
            install(ui.ctx(), &theme);
            *installed = Some(theme);
        }
        jobs.attach(ui.ctx().clone());
        // Hidden for an armed capture (`recording-input.md`) or in
        // the system tray: the window unmaps and no panels show, but
        // frames keep flowing (a tick pace) so the app polls the
        // capture to its finish and the tray's picks to theirs.
        let now_tray_hidden = cx.tray_hidden();
        let now_hidden = cx.hidden_for_recording() || now_tray_hidden;
        if now_hidden != *window_hidden {
            *window_hidden = now_hidden;
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Visible(!now_hidden));
            // Coming back from the tray (its Focus, toggle or left
            // click) focuses the window it remaps; a capture's unhide
            // leaves focus to the window manager.
            if !now_hidden && *tray_hidden {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Focus);
            }
        }
        *tray_hidden = now_tray_hidden;
        if cx.take_focus_request() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Focus);
        }
        if cx.take_quit_request() {
            // Hide first, then close: quitting must not map the
            // window just to tear it down.
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Visible(false));
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
        if now_hidden {
            crate::Repaint::Tick.apply(ui.ctx());
        } else {
            let mut root = root;
            let mut show_cx = ShowCx::new(ui, Path::root(), cx, &mut intents, &theme, textures);
            root.show(&mut show_cx);
        }
    }
    if !intents.is_empty() || *window_hidden {
        app.apply(intents);
    }
}

struct ShellApp<A: App> {
    app: A,
    installed: Option<Theme>,
    frames: u32,
    textures: crate::widgets::texture::TextureStore,
    window_hidden: bool,
    /// The tray-hidden state the previous frame left, for the
    /// focus-on-remap above.
    tray_hidden: bool,
}

impl<A: App + 'static> eframe::App for ShellApp<A> {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        run_frame(
            ui,
            &mut self.app,
            &mut self.installed,
            &mut self.frames,
            &mut self.textures,
            &mut self.window_hidden,
            &mut self.tray_hidden,
        );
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
                installed: None,
                frames: 0,
                textures: crate::widgets::texture::TextureStore::new(),
                window_hidden: false,
                tray_hidden: false,
            }))
        }),
    )?;
    Ok(())
}

/// The native window icon (title bar, taskbar, Alt-Tab) from the
/// brand SVG, at the old app's 256px.
fn window_icon() -> egui::IconData {
    match crate::assets::app_icon_rgba(256) {
        Some((rgba, width, height)) => egui::IconData {
            rgba,
            width,
            height,
        },
        None => egui::IconData::default(),
    }
}

/// Run the app in its window until closed.
pub fn run<A: App + 'static>(options: ShellOptions, app: A) -> Result<(), RunError> {
    #[cfg(target_os = "linux")]
    install_desktop_entry(options.app_id, &options.title);
    let viewport = egui::ViewportBuilder::default()
        .with_inner_size([options.size[0], options.size[1]])
        .with_title(&options.title)
        .with_app_id(options.app_id)
        .with_icon(window_icon())
        .with_resizable(true);
    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let app_id = options.app_id.to_string();
    eframe::run_native(
        &app_id,
        native_options,
        Box::new(move |_creation| {
            Ok(Box::new(ShellApp {
                app,
                installed: None,
                frames: 0,
                textures: crate::widgets::texture::TextureStore::new(),
                window_hidden: false,
                tray_hidden: false,
            }))
        }),
    )?;
    Ok(())
}

/// Freedesktop `.desktop` entry + icon for unsandboxed Linux runs:
/// GNOME/COSMIC resolve Wayland dock icons (and portal dialog
/// names) from `<app_id>.desktop` in the XDG data dirs, which no
/// window icon can supply. Written or refreshed at startup, beside
/// the old app's own entry; no-op inside Flatpak.
#[cfg(target_os = "linux")]
fn install_desktop_entry(app_id: &str, title: &str) {
    if crate::env::var_os("FLATPAK_ID").is_some() {
        return;
    }
    let Some(data_home) = data_home() else {
        return;
    };
    let Some(exec) = launcher_path() else {
        return;
    };
    let desktop = data_home
        .join("applications")
        .join(format!("{app_id}.desktop"));
    let icon = data_home
        .join("icons/hicolor/scalable/apps")
        .join(format!("{app_id}.svg"));
    for (path, contents) in [
        (
            desktop,
            desktop_entry_text(app_id, title, &exec).into_bytes(),
        ),
        (icon, crate::assets::APP_ICON_SVG.to_vec()),
    ] {
        if let Err(error) = write_if_changed(&path, &contents) {
            sqyre_ports::diag::note(&format!("desktop entry: {}: {error}", path.display()));
        }
    }
}

/// Render the desktop entry for `app_id`/`title` launching `exec`.
#[cfg(target_os = "linux")]
fn desktop_entry_text(app_id: &str, title: &str, exec: &FsPath) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name={title}\n\
         Comment=Desktop macro builder — screen-aware automation\n\
         Categories=Development;Utility;\n\
         Keywords={app_id};macro;automation;ocr;image-search;macro-recorder;auto-clicker;hotkey;\n\
         Icon={app_id}\n\
         Exec={exec}\n\
         Terminal=false\n\
         StartupWMClass={app_id}\n",
        exec = quote_exec_arg(&exec.to_string_lossy()),
    )
}

#[cfg(target_os = "linux")]
fn data_home() -> Option<PathBuf> {
    crate::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| crate::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
}

/// AppImage runs from a transient mount; `$APPIMAGE` is the stable file to launch.
#[cfg(target_os = "linux")]
fn launcher_path() -> Option<PathBuf> {
    crate::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok())
}

/// Quote per the Desktop Entry spec `Exec` rules (reserved chars, `%` field codes).
#[cfg(target_os = "linux")]
fn quote_exec_arg(arg: &str) -> String {
    let needs_quotes = arg.chars().any(|c| {
        c.is_whitespace()
            || matches!(
                c,
                '"' | '\''
                    | '\\'
                    | '`'
                    | '$'
                    | '*'
                    | '?'
                    | '#'
                    | '('
                    | ')'
                    | '<'
                    | '>'
                    | '~'
                    | '|'
                    | '&'
                    | ';'
            )
    });
    let escaped = arg.replace('%', "%%");
    if !needs_quotes {
        return escaped;
    }
    let mut out = String::with_capacity(escaped.len() + 2);
    out.push('"');
    for c in escaped.chars() {
        if matches!(c, '"' | '`' | '$' | '\\') {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

#[cfg(target_os = "linux")]
fn write_if_changed(path: &FsPath, contents: &[u8]) -> std::io::Result<()> {
    if std::fs::read(path).is_ok_and(|cur| cur == contents) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, contents)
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
    fn desktop_entry_points_exec_at_binary() {
        let entry = desktop_entry_text("com.sqyre.app", "Sqyre", FsPath::new("/opt/sqyre"));
        assert!(entry.contains("\nExec=/opt/sqyre\n"));
        assert!(entry.contains("\nName=Sqyre\n"));
        assert!(entry.contains("\nIcon=com.sqyre.app\n"));
        assert!(entry.contains("\nStartupWMClass=com.sqyre.app\n"));
        assert!(entry.contains("\nKeywords=com.sqyre.app;"));
        assert_eq!(entry.matches("Exec=").count(), 1);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn exec_quotes_reserved_chars() {
        assert_eq!(quote_exec_arg("/a/b"), "/a/b");
        assert_eq!(quote_exec_arg("/my dir/sq$"), "\"/my dir/sq\\$\"");
        assert_eq!(quote_exec_arg("/100%/sqyre"), "/100%%/sqyre");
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

    struct ThemeApp {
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

        fn frame(&mut self) -> crate::view::Frame<'_, Self::Root<'_>> {
            crate::view::Frame {
                root: EmptyRoot,
                cx: &self.cx,
                jobs: self.jobs.clone(),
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
            theme: Theme::brand(),
            jobs: crate::Jobs::new(),
            cx: crate::view::FrameCx::new(
                Arc::new(crate::Services::unavailable()),
                Arc::new(parking_lot::Mutex::new(crate::Problems::new())),
                Arc::new(crate::RefOptions::default()),
            ),
        };
        let mut installed: Option<Theme> = None;
        let mut frames = 0;
        let mut textures = crate::widgets::texture::TextureStore::new();
        let mut window_hidden = false;
        let mut tray_hidden = false;
        ctx.run_ui(egui::RawInput::default(), |ui| {
            run_frame(
                ui,
                &mut app,
                &mut installed,
                &mut frames,
                &mut textures,
                &mut window_hidden,
                &mut tray_hidden,
            );
        })
        .drop_without_applying_deltas();
        let gold = ctx.global_style().visuals.hyperlink_color;
        assert_eq!(gold, to_egui_color(BRAND_GOLD));

        app.theme = Theme::with_accent(Color::rgb(255, 0, 0));
        ctx.run_ui(egui::RawInput::default(), |ui| {
            run_frame(
                ui,
                &mut app,
                &mut installed,
                &mut frames,
                &mut textures,
                &mut window_hidden,
                &mut tray_hidden,
            );
        })
        .drop_without_applying_deltas();
        let red = ctx.global_style().visuals.hyperlink_color;
        assert_eq!(red, to_egui_color(Color::rgb(255, 0, 0)));
        assert_ne!(gold, red);
    }

    /// A tray-hidden window unmaps (the shell's hidden state follows
    /// the app's), a quit request is taken once, and showing the
    /// window again remaps it.
    #[test]
    fn tray_hidden_unmaps_and_quit_is_taken_once() {
        let ctx = egui::Context::default();
        let mut app = ThemeApp {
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
        let mut installed: Option<Theme> = None;
        let mut frames = 0;
        let mut textures = crate::widgets::texture::TextureStore::new();
        let mut window_hidden = false;
        let mut tray_hidden = false;
        let frame = |app: &mut ThemeApp,
                     installed: &mut Option<Theme>,
                     frames: &mut u32,
                     textures: &mut crate::widgets::texture::TextureStore,
                     window_hidden: &mut bool,
                     tray_hidden: &mut bool| {
            ctx.run_ui(egui::RawInput::default(), |ui| {
                run_frame(
                    ui,
                    app,
                    installed,
                    frames,
                    textures,
                    window_hidden,
                    tray_hidden,
                );
            })
            .drop_without_applying_deltas();
        };
        frame(
            &mut app,
            &mut installed,
            &mut frames,
            &mut textures,
            &mut window_hidden,
            &mut tray_hidden,
        );
        assert!(window_hidden, "tray-hidden unmaps the window");
        assert!(tray_hidden, "the shell remembers the tray state");
        assert!(
            !crate::ViewCx::take_quit_request(&app.cx),
            "the shell took the quit request"
        );
        app.cx.set_tray_hidden(false);
        frame(
            &mut app,
            &mut installed,
            &mut frames,
            &mut textures,
            &mut window_hidden,
            &mut tray_hidden,
        );
        assert!(!window_hidden, "showing from the tray remaps it");
        assert!(!tray_hidden);
    }

    #[test]
    fn fonts_include_phosphor_families() {
        let fonts = build_fonts();
        assert!(fonts.font_data.contains_key(PHOSPHOR_FAMILY));
        assert!(fonts.font_data.contains_key(PHOSPHOR_FILL_FAMILY));
    }
}
