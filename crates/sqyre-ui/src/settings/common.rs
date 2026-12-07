//! Shared Settings UI helpers and search keywords.

pub(crate) use super::rows::{query_matches, settings_section, SettingSection, SettingsRows};
use egui;
use std::path::PathBuf;

settings_section! {
    GENERAL_SECTION ["general", "application", "behavior"] {
        GENERAL_ROWS [] {
            SETTING_LOG_META ["log meta images", "meta images", "ocr", "debug frames", "memory", "action log", "log entries", "log cap"],
            SETTING_WORKER_THREADS ["cpu", "cpus", "threads", "worker", "workers", "rayon", "parallel", "cores", "image work"] if |f| f.worker_threads,
            SETTING_LAST_MACRO ["restore", "last macro", "remember", "reopen", "selected"],
            SETTING_CLOSE_TO_TRAY ["close", "close to tray", "tray", "minimize", "quit", "exit"],
            SETTING_START_MINIMIZED ["start minimized", "tray", "startup", "launch", "hidden"],
            SETTING_AUTOSTART ["autostart", "launch on login", "login", "boot", "startup"] if |f| f.autostart,
            SETTING_SUSPEND_CAPTURE ["sleep", "idle", "screen capture", "screen sharing", "wake", "suspend", "pipewire"] if |f| f.idle_capture_suspend,
        }
        GENERAL_DIAGNOSTICS [] {
            SETTING_DIAGNOSTICS ["diagnostic", "diagnostics", "diag", "diag.log", "debug", "troubleshoot", "crash", "log file"] if |f| f.diagnostics,
            SETTING_MEMORY_LOG ["memory", "memory log", "mem.log", "rss", "leak", "sample", "interval"] if |f| f.diagnostics,
        }
    }
}

settings_section! {
    MACROS_SECTION ["macros", "macro"] {
        SUBSECTION_PLAYBACK ["playback", "running", "execution"] {
            SETTING_HIGHLIGHT_ACTION ["highlight", "executing action", "active action", "tint"],
            SETTING_CLICK_FX ["click effect", "click", "flash", "marker", "cursor", "clicks land"],
            SETTING_RELEASE_HELD ["release", "held keys", "held buttons", "inputs", "macro ends"],
            SETTING_RESTORE_CURSOR ["cursor", "restore cursor", "mouse position", "restore"] if |f| f.restore_cursor,
            SETTING_OVERLAY_PRESS_STOPS ["overlay", "overlay button", "stop macro", "press"],
            SETTING_OVERLAY_IN_DETECTION ["overlay", "overlay button", "detection", "image search", "find pixel", "ocr"],
            SETTING_OVERLAY_OVER_SQYRE ["overlay", "overlay button", "over sqyre", "on top", "show overlay", "sqyre window"],
            SETTING_CLICK_FLASH_MS ["click", "flash", "marker", "duration", "milliseconds", "advanced"],
            SETTING_WHILE_BUDGET ["while", "safety budget", "iterations", "loop", "max_iterations", "endless", "stop endless", "advanced"],
            SETTING_RUN_MACRO_DEPTH ["run macro", "nesting", "depth", "recursion", "nested", "advanced"],
        }
        SUBSECTION_RECORDING ["recording", "record"] {
            SETTING_HIDE_WHILE_RECORDING ["hide", "recording", "points", "search areas", "snapshot"],
            SETTING_RECORD_THRESHOLDS ["recording", "record", "threshold", "wait", "pause", "move", "tap", "snap", "distance", "advanced"],
        }
        SUBSECTION_HOTKEYS ["hotkeys", "hotkey", "shortcuts"] {
            SETTING_HOTKEY_TAGS_FOCUSED ["hotkey", "hotkeys", "tags", "focused", "focus", "program", "while focused"],
            SETTING_PANIC_KEY ["panic", "panic key", "stop key", "esc", "escape", "abort", "emergency", "record"],
            SETTING_RETRIGGER ["hotkey", "while running", "restart", "retrigger", "already running", "running macro"],
            SETTING_DEFAULT_TRIGGER ["hotkey", "trigger", "press", "release", "new macro", "fire"],
        }
        SUBSECTION_IMAGE_SEARCH ["image search", "detection"] {
            SETTING_VARIANT_EXIT_EARLY ["variant", "variants", "exit early", "early exit", "first match", "image search", "icon variants"],
            SETTING_IMAGE_SEARCH_DISTANCE ["image search", "close-match", "close match", "distance", "duplicate", "nearby", "advanced"],
        }
        SUBSECTION_ACTION_DEFAULTS ["defaults", "new actions", "new macros", "action defaults"] {
            SETTING_DEFAULT_DELAYS ["delay", "delays", "keyboard", "mouse", "new macro", "default"],
            SETTING_LOG_IMAGE_EDGE ["log image", "max edge", "image size", "meta image", "annotated", "advanced"],
            SETTING_ACTION_DEFAULTS_RESET ["reset", "saved defaults", "action defaults", "save as default"],
        }
    }
}

settings_section! {
    SOUND_SECTION ["sound", "audio", "cue"] {
        SOUND_ROWS [] {
            SETTING_FINISH_SOUND ["finish sound", "macro finishes", "complete"],
            SETTING_UI_SOUNDS ["ui sounds", "adding", "deleting", "add/delete"],
            SETTING_SOUND_VOLUME ["volume", "sound volume"],
            SETTING_SOUND_FILES ["sound file", "custom sound", "mp3", "cue file", "built-in"],
        }
    }
}

settings_section! {
    PERMISSIONS_SECTION ["permissions", "permission", "screen recording", "input group", "bazzite", "atomic", "hotkeys", "portal", "wayland", "access", "revoke"] {
        PERMISSIONS_ROWS [] {
            PERMISSIONS_PANEL ["permissions", "screen recording", "input device", "input group", "global shortcuts", "hotkeys", "automation", "usermod", "portal", "wayland", "evdev", "revoke", "accessibility", "notifications"],
        }
    }
}

settings_section! {
    DATA_SECTION ["data", "folder", "backup", "restore", "archive"] {
        DATA_ROWS [] {
            DATA_LOCATION ["data folder", "data directory", sqyre_ports::APP_ID, sqyre_ports::APP_DIR_NAME, "location", "choose location", "open folder", "flatpak", "host", "sandbox"],
            DATA_BACKUP ["backup", "automatic backups", "interval", "keep at most", "restore", "archive", "zip"],
            SETTING_BACKUP_DIR ["backup folder", "backup directory", "backups folder", "destination", "backup location"],
        }
    }
}

settings_section! {
    UPDATES_SECTION ["updates", "github", "release", "version"] {
        UPDATES_ROWS [] {
            SETTING_UPDATE_VERSION ["current version", "version"],
            SETTING_AUTO_UPDATE ["check for updates", "startup", "auto update", "automatic"] if |f| !f.flatpak,
            SETTING_UPDATE_INTERVAL ["interval", "check every", "hours", "frequency", "update check"] if |f| !f.flatpak,
            SETTING_UPDATE_PRERELEASE ["prerelease", "pre-release", "beta", "release candidate", "rc"] if |f| !f.flatpak,
            SETTING_UPDATE_ACTIONS ["check now", "download", "install", "restart", "update status"],
        }
    }
}

settings_section! {
    APPEARANCE_SECTION ["appearance", "theme", "display"] {
        APPEARANCE_ROWS [] {
            SETTING_COMPACT_HEADERS ["compact", "program headers", "icons", "headers"],
            SETTING_EMPTY_HEADERS ["empty", "program headers", "headers", "hide"],
            SETTING_WINDOW_BORDER ["window border", "border", "outline"],
            SETTING_WINDOW_DECORATIONS ["os title bar", "title bar", "decorations", "borderless", "frameless", "window chrome"],
            SETTING_RUN_GLOW ["run button", "glow", "pulse", "animation"],
            SETTING_PREVIEW_OUTLINE ["preview", "preview outline", "desktop outline", "location", "location box", "tooltip", "monitor", "gold box"],
            SETTING_ACCENT ["accent", "accent color", "gold", "theme color", "highlight color"],
            SETTING_FONT_FAMILY ["font family", "monospace", "font", "typeface", "hack"],
            SETTING_MONO_SIZE ["mono", "monospace", "code font", "font size", "yaml"],
            SETTING_FONT_SIZE ["font size", "font", "text size"],
            SETTING_UI_SCALE ["ui scale", "scale", "padding"],
            SETTING_ACTION_COLORS ["action colors", "macro tree", "colors", "colour", "pastel"],
        }
    }
}

/// Appearance also matches action-color category labels ("Detection", …).
pub(crate) fn action_color_label_matches(q: &str, label: &str) -> bool {
    !q.is_empty() && query_matches(q, &[label])
}

/// Numeric `num_entry` that writes back and reports whether to mark dirty.
pub(crate) fn dirty_num<Num: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    value: &mut Num,
    tip: &str,
    configure: impl FnOnce(crate::widgets::NumEntry<'_, Num>) -> crate::widgets::NumEntry<'_, Num>,
) -> bool {
    let mut v = *value;
    let changed = ui
        .add(configure(crate::widgets::num_entry(&mut v)).tip(tip))
        .changed();
    if changed {
        *value = v;
    }
    changed
}

/// Integer `num_entry` that writes back and reports whether to mark dirty.
pub(crate) fn dirty_i32(
    ui: &mut egui::Ui,
    value: &mut i32,
    tip: &str,
    configure: impl FnOnce(crate::widgets::NumEntry<'_, i32>) -> crate::widgets::NumEntry<'_, i32>,
) -> bool {
    dirty_num(ui, value, tip, configure)
}

/// Labeled horizontal row: `label` + [`dirty_num`].
pub(crate) fn dirty_labeled_num<Num: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    value: &mut Num,
    label: impl Into<egui::WidgetText>,
    tip: &str,
    configure: impl FnOnce(crate::widgets::NumEntry<'_, Num>) -> crate::widgets::NumEntry<'_, Num>,
) -> bool {
    let mut dirty = false;
    ui.horizontal(|ui| {
        ui.label(label);
        dirty = dirty_num(ui, value, tip, configure);
    });
    dirty
}

/// Float `num_entry` that writes back and reports whether to mark dirty.
pub(crate) fn dirty_f32(
    ui: &mut egui::Ui,
    value: &mut f32,
    tip: &str,
    configure: impl FnOnce(crate::widgets::NumEntry<'_, f32>) -> crate::widgets::NumEntry<'_, f32>,
) -> bool {
    dirty_num(ui, value, tip, configure)
}

/// Tip-named Reset chrome (Settings keeps checkbox prose; action verbs are icons).
pub(crate) fn settings_reset_btn(ui: &mut egui::Ui, tip: &str) -> egui::Response {
    ui.add(crate::widgets::Button::icon(
        egui_phosphor::regular::ARROW_COUNTER_CLOCKWISE,
        tip,
    ))
}

pub(crate) fn settings_choose_btn(ui: &mut egui::Ui, tip: &str) -> egui::Response {
    crate::widgets::pick_icon_button(ui, tip)
}

pub(crate) fn settings_folder_btn(ui: &mut egui::Ui, tip: &str) -> egui::Response {
    ui.add(crate::widgets::Button::icon(
        egui_phosphor::regular::FOLDER_OPEN,
        tip,
    ))
}

/// Bold title for a group of settings within a section page.
pub(crate) fn subsection_heading(ui: &mut egui::Ui, title: &str) {
    ui.label(egui::RichText::new(title).strong());
}

/// If the user picked `.sqyre` itself, use it; otherwise treat the pick as its parent.
pub(crate) fn resolve_sqyre_dir_from_pick(picked: PathBuf) -> PathBuf {
    if picked
        .file_name()
        .is_some_and(|n| n == sqyre_ports::APP_DIR_NAME)
    {
        picked
    } else {
        picked.join(sqyre_ports::APP_DIR_NAME)
    }
}
