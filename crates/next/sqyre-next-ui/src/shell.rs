//! The eframe shell glue: builds the one `egui::Style` and font
//! definitions from theme data (decision 1), drives frames, and
//! applies intents after each frame. The theme names no egui type;
//! this module is where theme values become egui objects.

use sqyre_next_theme::{Line, TextRole, Theme, PHOSPHOR_FAMILY, PHOSPHOR_FILL_FAMILY};

use crate::path::Path;
use crate::view::{App, ShowCx, View};

/// What `run` needs from the app binary: window title/id/size and the
/// look. Pages and settings fill these in `next-app`.
pub struct ShellOptions {
    pub title: String,
    pub app_id: &'static str,
    pub size: [f32; 2],
    pub theme: Theme,
}

impl Default for ShellOptions {
    fn default() -> Self {
        Self {
            title: "Sqyre".to_string(),
            app_id: "com.sqyre.app",
            size: [960.0, 640.0],
            theme: Theme::brand(),
        }
    }
}

/// Why the shell could not start.
#[derive(Debug, thiserror::Error)]
pub enum RunError {
    #[error("could not start the window: {0}")]
    Native(#[from] eframe::Error),
}

pub(crate) fn to_egui_color(color: sqyre_next_theme::Color) -> egui::Color32 {
    let [r, g, b, a] = color.to_rgba();
    egui::Color32::from_rgba_unmultiplied(r, g, b, a)
}

pub(crate) fn readable_on(color: egui::Color32) -> egui::Color32 {
    let [r, g, b, _] = color.to_srgba_unmultiplied();
    to_egui_color(sqyre_next_theme::Color::rgb(r, g, b).readable_on())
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

fn install(ctx: &egui::Context, theme: &Theme) {
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
    ctx.set_theme(egui::ThemePreference::Dark);
    ctx.set_visuals_of(egui::Theme::Dark, build_visuals(theme));
    ctx.set_fonts(build_fonts());
    ctx.set_global_style(build_style(theme));
}

/// One frame: install the look once, show the root, apply intents.
pub(crate) fn run_frame<A: App>(
    ui: &mut egui::Ui,
    app: &mut A,
    theme: &Theme,
    installed: &mut bool,
    frames: &mut u32,
) {
    if !*installed {
        install(ui.ctx(), theme);
        *installed = true;
    }
    // egui panel rects settle over the first frames (the centre
    // panel's rect comes from the previous frame's panel widths);
    // request a few extra frames so the layout the user sees is the
    // settled one, not the first frame's overlap.
    if *frames < 3 {
        ui.ctx().request_repaint();
    }
    *frames += 1;
    let mut intents = Vec::new();
    {
        let crate::view::Frame { root, cx, jobs } = app.frame();
        jobs.attach(ui.ctx().clone());
        let mut root = root;
        let mut show_cx = ShowCx::new(ui, Path::root(), cx, &mut intents, theme);
        root.show(&mut show_cx);
    }
    if !intents.is_empty() {
        app.apply(intents);
    }
}

struct ShellApp<A: App> {
    options: ShellOptions,
    app: A,
    installed: bool,
    frames: u32,
}

impl<A: App + 'static> eframe::App for ShellApp<A> {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        run_frame(
            ui,
            &mut self.app,
            &self.options.theme,
            &mut self.installed,
            &mut self.frames,
        );
    }

    fn persist_egui_memory(&self) -> bool {
        true
    }
}

/// Run the app in its window until closed.
pub fn run<A: App + 'static>(options: ShellOptions, app: A) -> Result<(), RunError> {
    let viewport = egui::ViewportBuilder::default()
        .with_inner_size([options.size[0], options.size[1]])
        .with_title(&options.title)
        .with_resizable(true);
    let native_options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    let shell_options = ShellOptions {
        title: options.title.clone(),
        ..options
    };
    let app_id = shell_options.app_id.to_string();
    eframe::run_native(
        &app_id,
        native_options,
        Box::new(move |_creation| {
            Ok(Box::new(ShellApp {
                options: shell_options,
                app,
                installed: false,
                frames: 0,
            }))
        }),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn style_uses_theme_text_sizes() {
        let style = build_style(&Theme::brand());
        assert_eq!(
            style.text_styles[&egui::TextStyle::Body].size,
            Theme::brand().text_size(TextRole::Body)
        );
        assert!(style.visuals.dark_mode);
    }

    #[test]
    fn fonts_include_phosphor_families() {
        let fonts = build_fonts();
        assert!(fonts.font_data.contains_key(PHOSPHOR_FAMILY));
        assert!(fonts.font_data.contains_key(PHOSPHOR_FILL_FAMILY));
    }
}
