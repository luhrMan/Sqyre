//! Form field helpers (text, search, combo).
use egui;

use super::text::selected_text_hover;

/// Options for [`show_combo_ui`].
#[derive(Clone, Copy)]
pub(crate) struct ComboUiOpts {
    /// Fixed closed-button / popup width; `None` uses [`egui::Spacing::combo_width`].
    pub width: Option<f32>,
    /// Max popup body height; `None` uses [`egui::Spacing::combo_height`].
    pub height: Option<f32>,
    /// Truncate the closed-button label.
    pub truncate: bool,
    pub(crate) close_behavior: egui::PopupCloseBehavior,
}

impl Default for ComboUiOpts {
    fn default() -> Self {
        Self {
            width: None,
            height: None,
            truncate: false,
            close_behavior: egui::PopupCloseBehavior::CloseOnClick,
        }
    }
}

/// Like [`egui::ComboBox::show_ui`], but with a trailing-pad scroll-host frame so the
/// floating bar sits near the fill edge (spacing-roles example map). Do not use
/// [`egui::ComboBox::show_ui`] — its capped ScrollArea keeps the bar inset.
pub(crate) fn show_combo_ui<R>(
    ui: &mut egui::Ui,
    id_salt: impl egui::AsIdSalt,
    selected_text: impl Into<egui::WidgetText>,
    opts: ComboUiOpts,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<Option<R>> {
    let button_id = ui.make_persistent_id(egui::IdSalt::new(id_salt));
    let popup_id = button_id.with("popup");
    let is_open = egui::Popup::is_id_open(ui.ctx(), popup_id);
    let selected: egui::WidgetText = selected_text.into();
    let accessible = selected.text().to_owned();
    let min_width = opts.width.unwrap_or_else(|| ui.spacing().combo_width);
    let height = opts
        .height
        .unwrap_or_else(|| ui.spacing().combo_height)
        .max(1.0);
    let wrap_mode = if opts.truncate {
        egui::TextWrapMode::Truncate
    } else {
        ui.wrap_mode()
    };

    let button_response =
        paint_combo_button(ui, button_id, is_open, selected, wrap_mode, min_width);
    button_response.widget_info(|| {
        let mut info = egui::WidgetInfo::new(egui::WidgetType::ComboBox);
        info.enabled = ui.is_enabled();
        info.current_text_value = Some(accessible.clone());
        info
    });

    let inner = egui::Popup::menu(&button_response)
        .id(popup_id)
        .width(button_response.rect.width())
        .close_behavior(opts.close_behavior)
        .style(egui::style::StyleModifier::default())
        .show(|ui| show_flush_combo_scroll(ui, height, add_contents))
        .map(|r| r.inner);

    egui::InnerResponse {
        inner,
        response: button_response,
    }
}

/// Closed combo face (text + dropdown triangle), matching egui's ComboBox chrome.
pub(super) fn paint_combo_button(
    ui: &mut egui::Ui,
    button_id: egui::Id,
    is_open: bool,
    selected_text: egui::WidgetText,
    wrap_mode: egui::TextWrapMode,
    min_width: f32,
) -> egui::Response {
    let margin = ui.spacing().button_padding;
    let where_bg = ui.painter().add(egui::Shape::Noop);

    let mut outer = ui.available_rect_before_wrap();
    outer.set_height(outer.height().max(ui.spacing().interact_size.y));
    let inner = outer.shrink2(margin);
    let mut content_ui = ui.new_child(egui::UiBuilder::new().max_rect(inner));

    let icon_spacing = content_ui.spacing().icon_spacing;
    let icon_size = egui::Vec2::splat(content_ui.spacing().icon_width);
    let minimum_width = min_width - 2.0 * margin.x;
    let wrap_width = if wrap_mode == egui::TextWrapMode::Extend {
        f32::INFINITY
    } else {
        content_ui.available_width() - icon_spacing - icon_size.x
    };
    let galley = selected_text.into_galley(
        &content_ui,
        Some(wrap_mode),
        wrap_width,
        egui::TextStyle::Button,
    );
    let actual_width = (galley.size().x + icon_spacing + icon_size.x).max(minimum_width);
    let actual_height = galley.size().y.max(icon_size.y);
    let (_, rect) = content_ui.allocate_space(egui::vec2(actual_width, actual_height));

    let mut outer = content_ui.min_rect().expand2(margin);
    outer.set_height(outer.height().max(ui.spacing().interact_size.y));
    let response = ui.interact(outer, button_id, egui::Sense::click());

    if ui.is_rect_visible(outer) {
        let visuals = if is_open {
            &ui.visuals().widgets.open
        } else {
            ui.style().interact(&response)
        };
        ui.painter().set(
            where_bg,
            egui::epaint::RectShape::new(
                outer.expand(visuals.expansion),
                visuals.corner_radius,
                visuals.weak_bg_fill,
                visuals.bg_stroke,
                egui::epaint::StrokeKind::Inside,
            ),
        );
        let icon_rect = egui::Align2::RIGHT_CENTER.align_size_within_rect(icon_size, rect);
        let icon_rect = icon_rect.expand(visuals.expansion);
        let tri = egui::Rect::from_center_size(
            icon_rect.center(),
            egui::vec2(icon_rect.width() * 0.7, icon_rect.height() * 0.45),
        );
        ui.painter().add(egui::Shape::convex_polygon(
            vec![tri.left_top(), tri.right_top(), tri.center_bottom()],
            visuals.fg_stroke.color,
            egui::Stroke::NONE,
        ));
        let text_rect = egui::Align2::LEFT_CENTER.align_size_within_rect(galley.size(), rect);
        ui.painter()
            .galley(text_rect.min, galley, visuals.text_color());
    }
    ui.advance_cursor_after_rect(outer);
    response
}

/// Cap the frame body height, then plain vertical scroll (host margin already
/// trailing-pad so the bar sits near the fill edge).
pub(super) fn show_flush_combo_scroll<R>(
    ui: &mut egui::Ui,
    max_height: f32,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.set_max_height(max_height);
    ui.set_min_width(ui.available_width());
    crate::layout::sqyre_scroll_area(
        crate::layout::ScrollAxis::Vertical,
        crate::layout::DragScroll::Never,
    )
    .show(ui, |ui| {
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        add_contents(ui)
    })
    .inner
}

pub(crate) fn combo_str(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    help_text: &str,
    value: &mut String,
    options: &[&str],
) {
    crate::layout::pair_labeled(ui, icon, label, |ui| {
        let display = if value.is_empty() {
            sqyre_domain::EMPTY_UNSET.to_string()
        } else {
            value.clone()
        };
        let mut custom = None;
        if !options.contains(&value.as_str()) && !value.is_empty() {
            custom = Some(value.clone());
        }
        let response = show_combo_ui(
            ui,
            label,
            display.clone(),
            ComboUiOpts {
                truncate: true,
                ..Default::default()
            },
            |ui| {
                for opt in options {
                    let text = if opt.is_empty() {
                        sqyre_domain::EMPTY_UNSET
                    } else {
                        opt
                    };
                    ui.selectable_value(value, (*opt).to_string(), text);
                }
                if let Some(c) = custom {
                    ui.selectable_value(value, c.clone(), c);
                }
            },
        )
        .response;
        selected_text_hover(ui, response, &display, help_text);
    });
}

pub(crate) fn combo_condition_operator(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    help_text: &str,
    value: &mut sqyre_domain::ConditionOperator,
) {
    use sqyre_domain::ConditionOperator;

    combo_enum(
        ui,
        icon,
        label,
        help_text,
        value,
        ConditionOperator::ALL,
        ConditionOperator::as_str,
    );
}

/// ComboBox over a closed set of copyable enum values.
pub(crate) fn combo_enum<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    help_text: &str,
    value: &mut T,
    options: &[T],
    display: impl Fn(T) -> &'static str,
) {
    crate::layout::pair_labeled(ui, icon, label, |ui| {
        let selected = display(*value);
        let response = show_combo_ui(
            ui,
            label,
            selected,
            ComboUiOpts {
                truncate: true,
                ..Default::default()
            },
            |ui| {
                for opt in options {
                    ui.selectable_value(value, *opt, display(*opt));
                }
            },
        )
        .response;
        selected_text_hover(ui, response, selected, help_text);
    });
}

/// Like [`combo_str`], but each option is `(stored value, display label)`.
///
/// When `value` is empty, the closed button and open-list highlight use
/// `empty_default` / its label without writing into `value` until the user picks.
pub(crate) fn combo_str_labeled(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    help_text: &str,
    value: &mut String,
    options: &[(&str, &str)],
    empty_default: &str,
) {
    crate::layout::pair_labeled(ui, icon, label, |ui| {
        let empty_label = options
            .iter()
            .find(|(v, _)| *v == empty_default)
            .map(|(_, l)| *l)
            .unwrap_or(empty_default);
        let display = if value.is_empty() {
            empty_label.to_string()
        } else {
            options
                .iter()
                .find(|(v, _)| *v == value.as_str())
                .map(|(_, l)| (*l).to_string())
                .unwrap_or_else(|| value.clone())
        };
        let current = if value.is_empty() {
            empty_default.to_string()
        } else {
            value.clone()
        };
        let mut custom = None;
        if !value.is_empty() && !options.iter().any(|(v, _)| *v == value.as_str()) {
            custom = Some(value.clone());
        }
        let response = show_combo_ui(
            ui,
            label,
            display.clone(),
            ComboUiOpts {
                truncate: true,
                ..Default::default()
            },
            |ui| {
                for &(stored, shown) in options {
                    #[expect(clippy::disallowed_methods, reason = "list row in a dropdown / suggestion popup, not a button (out of widgets::Button scope)")]
                    let picked = ui.selectable_label(current == stored, shown).clicked();
                    if picked {
                        *value = stored.to_string();
                    }
                }
                if let Some(c) = custom {
                    ui.selectable_value(value, c.clone(), c);
                }
            },
        )
        .response;
        selected_text_hover(ui, response, &display, help_text);
    });
}
