//! Sqyre UI layer shared by `sqyre-app`, `sqyre-overlay`, and Android.
//!
//! - [`theme`]: design tokens, egui visuals, and the brand S geometry.
//! - [`layout`]: app shell, side panels, dialogs, rows, sections, scroll, focus navigation.
//! - [`widgets`]: buttons, fields, chips, menus, spinners, image views, status line.
//! - [`text`]: text measurement, elision, fuzzy matching.
//! - [`help`]: static tooltip registries (`h::` editor fields, `help::chrome` as `ht::`).
//! - [`icons`]: entity-kind and action glyphs, icon textures, item variants,
//!   overlay button glyphs; [`assets`]: embedded brand SVGs.
//! - [`model`]: egui-free presentation model (display params, action colors).
//!
//! - [`host`]: services the shell installs ([`host::Host`]) and the small shell
//!   interfaces beside it (match engine, file picks, wake, catalog seed, warnings).
//!
//! No app, executor, capture, or overlay types. See `docs/examples/ui/`.

pub mod action_logs_ui;
pub mod action_tooltip;
pub mod add_action;
pub mod assets;
pub mod change_observer;
pub mod command_palette;
pub mod data_editor;
pub mod demo_data;
pub(crate) mod editor_programs;
pub mod help;
pub mod host;
pub mod hotkey_chooser;
pub mod icons;
pub mod layout;
pub mod macro_page;
pub(crate) mod model;
pub mod paint_ctx;
pub mod permissions;
pub mod pickers;
pub mod preview_tooltip;
pub mod record;
pub mod run;
pub mod screen_pick;
pub mod settings;
#[cfg(test)]
pub(crate) mod test_catalog;
pub(crate) mod text;
pub mod theme;
pub mod toolbar;
pub mod tree;
pub mod variables_panel;
pub mod vars;
pub mod widgets;
