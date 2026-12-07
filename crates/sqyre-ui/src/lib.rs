//! Sqyre UI layer shared by `sqyre-app`, `sqyre-overlay`, and Android.
//!
//! - [`theme`]: design tokens, egui visuals, and the brand S geometry.
//! - [`layout`]: app shell, side panels, dialogs, rows, sections, scroll, focus navigation.
//! - [`widgets`]: buttons, fields, chips, menus, spinners, image views, status line.
//! - [`text`]: text measurement, elision, fuzzy matching.
//! - [`help`] / [`help_text`]: static tooltip registries (`h::` / `ht::`).
//! - [`icons`]: entity-kind glyphs; [`assets`]: embedded brand SVGs.
//! - [`model`]: egui-free presentation model (display params, action colors, glyphs).
//!
//! - [`host`]: native services the shell installs (window directory).
//! - [`icon_cache`]: catalog / process icon textures.
//!
//! No app, executor, capture, or overlay types. See `docs/examples/ui/`.

pub mod action_logs_ui;
pub mod action_tooltip;
pub mod add_action;
pub mod assets;
pub mod catalog_seed;
pub(crate) mod collection_capture;
pub mod command_palette;
pub mod data_editor;
pub(crate) mod data_editor_preview;
pub mod demo_data;
pub(crate) mod demo_icons;
pub mod desktop;
pub(crate) mod editor_programs;
pub mod file_pick;
pub mod help;
pub mod help_text;
pub mod host;
pub mod hotkey_chooser;
pub mod icon_cache;
pub(crate) mod icon_variants;
pub mod icons;
pub mod layout;
pub mod log;
pub mod macro_list;
pub mod macro_meta;
pub mod macro_prompt_builder;
pub mod macro_yaml_builder;
pub mod match_engine;
pub mod model;
pub mod overlay_icons;
pub mod paint_ctx;
pub mod permissions;
pub mod pickers;
pub mod preview_tooltip;
pub mod record;
pub mod run_gate;
pub mod run_prompt;
pub mod screen_pick;
pub mod settings;
pub mod text;
pub mod theme;
pub mod toolbar;
pub mod tree;
pub mod variables_panel;
pub mod vars;
pub mod widgets;
