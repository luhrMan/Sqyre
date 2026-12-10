//! Fold the live monitor layout into a catalog and seed `General` from it.

use super::{ensure_general_program, ProgramCatalog};
use crate::{Database, Result};
use sqyre_domain::Macro;
use sqyre_ports::DesktopRect;
use sqyre_ports::MonitorLayout;
use std::sync::Arc;

fn layout_rects(layout: &dyn MonitorLayout) -> Vec<DesktopRect> {
    layout.preferred_rects()
}

fn parse_resolution_wh(key: &str) -> Option<(i32, i32)> {
    let (w, h) = key.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

impl ProgramCatalog {
    /// Set resolution + DPI scale from the primary monitor and refresh the
    /// monitor layout used for slot-relative resolve. No-op for a layout with
    /// no displays.
    pub fn apply_monitor_layout(&mut self, layout: &dyn MonitorLayout) {
        if let Some(key) = layout.primary_resolution_key() {
            self.set_resolution_key(key);
        }
        if let Some(scale) = layout.primary_scale() {
            self.set_runtime_scale(scale);
        }
        let rects = layout_rects(layout);
        // Never shrink the catalog layout from a transient incomplete source —
        // that remaps slot identities (right display becomes "Monitor 1") and
        // reseeds General over the wrong geometry.
        let cached = self.monitor_rects();
        if !rects.is_empty()
            && rects.as_slice() != cached
            && (cached.is_empty() || rects.len() >= cached.len())
        {
            self.set_monitor_rects(rects);
        }
    }

    /// Live monitor rects for seeding, else the cached layout, else a single
    /// display from the resolution key (1920×1080 when unset).
    pub fn seed_monitor_rects(&self, layout: &dyn MonitorLayout) -> Vec<DesktopRect> {
        let live = layout_rects(layout);
        let cached = self.monitor_rects();
        if !live.is_empty() {
            // Keep the richer cached layout when live briefly reports fewer outputs.
            if !cached.is_empty() && live.len() < cached.len() {
                return cached.to_vec();
            }
            return live;
        }
        if !cached.is_empty() {
            return cached.to_vec();
        }
        let (w, h) = parse_resolution_wh(self.resolution_key()).unwrap_or((1920, 1080));
        vec![DesktopRect { x: 0, y: 0, w, h }]
    }

    /// Create/update the seeded `General` program for the seeding layout.
    /// Returns `true` when the catalog changed.
    pub fn seed_general_program(&mut self, layout: &dyn MonitorLayout) -> Result<bool> {
        let monitors = self.seed_monitor_rects(layout);
        self.set_monitor_rects(monitors.clone());
        let summary = monitors
            .iter()
            .map(|r| format!("{}x{}+{}+{}", r.w, r.h, r.x, r.y))
            .collect::<Vec<_>>()
            .join(";");
        sqyre_ports::event_log(
            "SQYRE_GENERAL",
            &[
                ("monitors", &monitors.len().to_string()),
                ("layout", &summary),
            ],
        );
        ensure_general_program(self, &monitors)
    }
}

impl Database {
    /// Apply the monitor layout, seed `General` if needed, and write `db.yaml`
    /// when it changed. Returns `true` when the catalog was saved.
    pub fn prepare_catalog(
        &mut self,
        catalog: &mut ProgramCatalog,
        layout: &dyn MonitorLayout,
    ) -> Result<bool> {
        catalog.apply_monitor_layout(layout);
        if !catalog.seed_general_program(layout)? {
            return Ok(false);
        }
        self.set_programs_from_catalog(catalog);
        self.save_default()?;
        Ok(true)
    }

    /// Sync the working macros + catalog into this database and write `db.yaml`.
    pub fn save_working_copy(&mut self, library: &crate::Library) -> Result<()> {
        self.broken.clone_from(library.broken());
        self.save_parts(library.macros(), library.catalog())
    }

    /// [`Self::save_working_copy`] from the two halves, for the Data
    /// Editor's save until it moves onto the library (entity-crud Phase 4).
    fn save_parts(&mut self, macros: &[Macro], catalog: &ProgramCatalog) -> Result<()> {
        self.set_programs_from_catalog(catalog);
        self.replace_macros(macros.iter().cloned());
        self.save_default()
    }

    /// [`Self::save_working_copy`], then reload `catalog` from the saved
    /// database. Keeps the runtime-only layout / resolution / scale (not in
    /// `db.yaml`) and the generation counter list caches invalidate on, then
    /// refreshes from the live layout (never shrinking a richer cache).
    pub fn save_and_reload_catalog(
        &mut self,
        macros: &[Macro],
        catalog: &mut ProgramCatalog,
        layout: &dyn MonitorLayout,
    ) -> Result<()> {
        let previous_generation = catalog.generation();
        let saved_rects = catalog.monitor_rects().to_vec();
        let saved_res_key = catalog.resolution_key().to_string();
        let saved_scale = catalog.runtime_scale();
        self.save_parts(macros, catalog)?;
        *catalog = Arc::unwrap_or_clone(self.program_catalog()?);
        // YAML reload resets generation to 0; keep ListCache invalidation working.
        catalog.continue_generation_after_reload(previous_generation);
        if !saved_rects.is_empty() {
            catalog.set_monitor_rects(saved_rects);
        }
        if !saved_res_key.is_empty() {
            catalog.set_resolution_key(saved_res_key);
        }
        catalog.set_runtime_scale(saved_scale);
        catalog.apply_monitor_layout(layout);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_ports::{DesktopRect, NoMonitors};

    struct TwoMonitors;

    impl MonitorLayout for TwoMonitors {
        fn preferred_rects(&self) -> Vec<DesktopRect> {
            vec![
                DesktopRect {
                    x: 0,
                    y: 0,
                    w: 1920,
                    h: 1080,
                },
                DesktopRect {
                    x: 1920,
                    y: 0,
                    w: 2560,
                    h: 1440,
                },
            ]
        }

        fn primary_resolution_key(&self) -> Option<String> {
            Some("1920x1080".into())
        }

        fn primary_scale(&self) -> Option<f32> {
            Some(1.25)
        }
    }

    #[test]
    fn seed_general_program_creates_general_once() {
        let mut cat = ProgramCatalog::default();
        cat.set_resolution_key("1920x1080");
        assert!(cat.seed_general_program(&NoMonitors).unwrap());
        assert!(cat.get(sqyre_domain::GENERAL_PROGRAM).is_some());
        assert!(!cat.seed_general_program(&NoMonitors).unwrap());
    }

    #[test]
    fn seed_rects_fall_back_to_resolution_key() {
        let mut cat = ProgramCatalog::default();
        cat.set_resolution_key("2560x1440");
        assert_eq!(
            cat.seed_monitor_rects(&NoMonitors),
            vec![DesktopRect::new(0, 0, 2560, 1440)]
        );
    }

    #[test]
    fn apply_layout_sets_key_scale_and_rects() {
        let mut cat = ProgramCatalog::default();
        cat.apply_monitor_layout(&TwoMonitors);
        assert_eq!(cat.resolution_key(), "1920x1080");
        assert_eq!(cat.runtime_scale(), 1.25);
        assert_eq!(cat.monitor_rects().len(), 2);
    }

    #[test]
    fn apply_layout_never_shrinks_richer_cache() {
        let mut cat = ProgramCatalog::default();
        cat.apply_monitor_layout(&TwoMonitors);
        struct One;
        impl MonitorLayout for One {
            fn preferred_rects(&self) -> Vec<DesktopRect> {
                vec![DesktopRect {
                    x: 0,
                    y: 0,
                    w: 800,
                    h: 600,
                }]
            }
            fn primary_resolution_key(&self) -> Option<String> {
                None
            }
            fn primary_scale(&self) -> Option<f32> {
                None
            }
        }
        cat.apply_monitor_layout(&One);
        assert_eq!(cat.monitor_rects().len(), 2);
    }
}
