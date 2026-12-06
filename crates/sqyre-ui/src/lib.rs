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
//! No app, executor, capture, or overlay types. See `docs/examples/ui/`.

pub mod assets;
pub mod help;
pub mod help_text;
pub mod icons;
pub mod layout;
pub mod macro_meta;
pub mod model;
pub mod record;
pub mod text;
pub mod theme;
pub mod tree;
pub mod vars;
pub mod widgets;
