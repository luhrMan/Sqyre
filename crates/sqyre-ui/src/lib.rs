//! Sqyre UI layer shared by `sqyre-app`, `sqyre-overlay`, and Android.
//!
//! - [`theme`]: design tokens and egui visuals (the Sqyre design system).
//! - [`layout`]: app shell, side panels, scroll areas, focus navigation.
//! - [`widgets`]: buttons, toggles, confirm rows, and other egui controls.
//! - [`model`]: egui-free presentation model (display params, action colors, glyphs).
//!
//! No app, executor, capture, or overlay types. See `docs/examples/ui/`.

pub mod layout;
pub mod model;
pub mod theme;
pub mod widgets;
