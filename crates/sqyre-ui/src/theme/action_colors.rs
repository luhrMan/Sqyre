//! Action category colors per egui context: the built-in pastels with the
//! user's Settings → Appearance overrides applied.

use crate::model::{default_action_pastel_color, ActionColorOverrides};
use egui::Color32;
use sqyre_persist::ActionColorPrefs;
use std::sync::Arc;

fn overrides_id() -> egui::Id {
    egui::Id::new("sqyre_action_color_overrides")
}

/// Install the category overrides from `prefs` on `ctx`.
pub(crate) fn set_action_colors(ctx: &egui::Context, prefs: &ActionColorPrefs) {
    let overrides = Arc::new(ActionColorOverrides::from_prefs(prefs));
    ctx.data_mut(|d| d.insert_temp(overrides_id(), overrides));
}

/// Category pastel for `action_type` on `ctx`, with the installed overrides.
pub(crate) fn action_color(ctx: &egui::Context, action_type: &str, is_dark: bool) -> Color32 {
    let rgba = match ctx.data(|d| d.get_temp::<Arc<ActionColorOverrides>>(overrides_id())) {
        Some(overrides) => overrides.pastel(action_type, is_dark),
        None => default_action_pastel_color(action_type, is_dark),
    };
    super::rgba(rgba)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::ACTION_COLOR_KEY_MOUSE_KEYBOARD;

    #[test]
    fn overrides_apply_only_to_the_context_they_were_set_on() {
        let mut prefs = ActionColorPrefs::default();
        prefs.set(ACTION_COLOR_KEY_MOUSE_KEYBOARD, "#112233".to_string());
        let styled = egui::Context::default();
        let plain = egui::Context::default();
        set_action_colors(&styled, &prefs);
        assert_eq!(
            action_color(&styled, "click", false),
            Color32::from_rgb(0x11, 0x22, 0x33)
        );
        assert_eq!(
            action_color(&plain, "click", false),
            super::super::rgba(default_action_pastel_color("click", false))
        );
        set_action_colors(&styled, &ActionColorPrefs::default());
        assert_eq!(
            action_color(&styled, "click", false),
            action_color(&plain, "click", false)
        );
    }
}
