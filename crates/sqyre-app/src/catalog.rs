#[cfg(feature = "native-runtime")]
use sqyre_domain::{CoordinateRef, Macro};
use sqyre_persist::{ensure_general_program, Database, MonitorRect, ProgramCatalog};
#[cfg(feature = "native-runtime")]
use sqyre_ports::{
    CollectionArea, CoordinateResolver, IconStore, ItemMeta, MacroLookup, PortError,
};
#[cfg(feature = "native-runtime")]
use std::collections::BTreeMap;
#[cfg(feature = "native-runtime")]
use std::path::PathBuf;
#[cfg(feature = "native-runtime")]
use std::sync::Arc;

/// Set catalog resolution + DPI scale from the primary monitor.
/// Also refreshes live monitor layout for slot-relative coordinate resolve.
/// No-op when capture is unavailable (headless / WASM editor).
pub fn apply_main_monitor_resolution(catalog: &mut ProgramCatalog) {
    #[cfg(feature = "native-runtime")]
    {
        use sqyre_ports::MonitorLayout;
        let layout = crate::native_capture::monitor_layout();
        if let Some(key) = layout.primary_resolution_key() {
            catalog.set_resolution_key(key);
        }
        if let Some(scale) = layout.primary_scale() {
            catalog.set_runtime_scale(scale);
        }
        let rects: Vec<MonitorRect> = layout
            .preferred_rects()
            .into_iter()
            .map(|r| (r.x, r.y, r.w, r.h))
            .collect();
        // Never shrink the catalog layout from a transient incomplete source —
        // that remaps slot identities (right display becomes "Monitor 1") and
        // reseeds General over the wrong geometry.
        let cached = catalog.monitor_rects();
        if !rects.is_empty()
            && rects.as_slice() != cached
            && (cached.is_empty() || rects.len() >= cached.len())
        {
            catalog.set_monitor_rects(rects);
        }
    }
    #[cfg(not(feature = "native-runtime"))]
    {
        let _ = catalog;
    }
}

/// Live monitor rects for seeding, or a single display from the catalog resolution key.
pub fn seed_monitor_rects(catalog: &ProgramCatalog) -> Vec<MonitorRect> {
    #[cfg(feature = "native-runtime")]
    {
        use sqyre_ports::MonitorLayout;
        let from_layout: Vec<MonitorRect> = crate::native_capture::monitor_layout()
            .preferred_rects()
            .into_iter()
            .map(|r| (r.x, r.y, r.w, r.h))
            .collect();
        let cached = catalog.monitor_rects();
        if !from_layout.is_empty() {
            // Keep the richer cached layout when live briefly reports fewer outputs.
            if !cached.is_empty() && from_layout.len() < cached.len() {
                return cached.to_vec();
            }
            return from_layout;
        }
        if !cached.is_empty() {
            return cached.to_vec();
        }
    }
    let (w, h) = parse_resolution_wh(catalog.resolution_key()).unwrap_or((1920, 1080));
    vec![(0, 0, w, h)]
}

fn parse_resolution_wh(key: &str) -> Option<(i32, i32)> {
    let (w, h) = key.split_once('x')?;
    Some((w.parse().ok()?, h.parse().ok()?))
}

/// Create/update the seeded `General` program when missing entries. Returns `true` if changed.
pub fn ensure_general_program_seeded(catalog: &mut ProgramCatalog) -> bool {
    let monitors = seed_monitor_rects(catalog);
    catalog.set_monitor_rects(monitors.clone());
    #[cfg(feature = "native-runtime")]
    {
        let n = monitors.len();
        let layout = monitors
            .iter()
            .map(|&(x, y, w, h)| format!("{w}x{h}+{x}+{y}"))
            .collect::<Vec<_>>()
            .join(";");
        sqyre_ports::event_log(
            "SQYRE_GENERAL",
            &[("monitors", &n.to_string()), ("layout", &layout)],
        );
    }
    let changed = match ensure_general_program(catalog, &monitors) {
        Ok(created) => created,
        Err(e) => {
            sqyre_ui::log::warn(format_args!("failed to seed General program: {e}"));
            false
        }
    };
    changed
}

/// Apply primary-monitor resolution, then seed `General` if needed and persist.
/// Returns `true` when the catalog was written to `db`.
pub fn prepare_catalog(catalog: &mut ProgramCatalog, db: &mut Database) -> bool {
    apply_main_monitor_resolution(catalog);
    if !ensure_general_program_seeded(catalog) {
        return false;
    }
    db.set_programs_from_catalog(catalog);
    if let Err(e) = db.save_default() {
        sqyre_ui::log::warn(format_args!("failed to save seeded General program: {e}"));
        return false;
    }
    true
}

#[cfg(feature = "native-runtime")]
pub struct CatalogResolver<'a>(pub sqyre_persist::CatalogView<'a>);

#[cfg(feature = "native-runtime")]
impl CoordinateResolver for CatalogResolver<'_> {
    fn resolve_point(&self, r: &CoordinateRef, macro_: &Macro) -> Result<(i32, i32), PortError> {
        self.0.resolve_point(r, macro_)
    }

    fn resolve_search_area(
        &self,
        r: &CoordinateRef,
        macro_: &Macro,
    ) -> Result<(i32, i32, i32, i32), PortError> {
        self.0.resolve_search_area(r, macro_)
    }

    fn member_grid(
        &self,
        program: &str,
        member: &sqyre_domain::AtlasMemberId,
    ) -> Result<(i32, i32), PortError> {
        if member.kind == sqyre_domain::AtlasMemberKind::Point {
            return Ok((1, 1));
        }
        let r = if program.is_empty() {
            CoordinateRef(member.name.clone())
        } else {
            CoordinateRef(format!("{program}~{}", member.name))
        };
        let sa = self.0.lookup_search_area(&r, self.0.resolution_key())?;
        Ok((sa.rows.max(1), sa.cols.max(1)))
    }

    fn collection_area(
        &self,
        r: &CoordinateRef,
        macro_: &Macro,
    ) -> Result<CollectionArea, PortError> {
        self.0.resolve_collection_area(r, macro_)
    }

    fn atlas_members(
        &self,
        program: &str,
        atlas: &str,
    ) -> Result<Vec<sqyre_domain::AtlasMemberId>, PortError> {
        Ok(self.0.lookup_atlas(program, atlas)?.enabled_members())
    }
}

#[cfg(feature = "native-runtime")]
pub struct CatalogIcons<'a>(pub sqyre_persist::CatalogView<'a>);

#[cfg(feature = "native-runtime")]
impl IconStore for CatalogIcons<'_> {
    fn variant_paths(&self, target: &str) -> Vec<PathBuf> {
        self.0.variant_paths(target)
    }

    fn mask_path(&self, target: &str) -> Option<PathBuf> {
        self.0.mask_path(target)
    }

    fn item_meta(&self, target: &str) -> Option<ItemMeta> {
        self.0.item_meta(target)
    }

    fn catalog_item_refs(&self) -> Vec<(String, ItemMeta)> {
        use sqyre_domain::PROGRAM_DELIMITER;
        let mut out = Vec::new();
        for prog in self.0.program_names() {
            let Some(pdata) = self.0.get(prog) else {
                continue;
            };
            for name in pdata.items.keys() {
                let target = format!("{prog}{PROGRAM_DELIMITER}{name}");
                let meta = self.0.item_meta(&target).unwrap_or_else(|| ItemMeta {
                    name: name.clone(),
                    ..Default::default()
                });
                out.push((target, meta));
            }
        }
        out
    }
}

/// Snapshot of macros available to RunMacro during a run.
#[cfg(feature = "native-runtime")]
pub struct SnapshotMacros(pub Arc<BTreeMap<String, Arc<Macro>>>);

#[cfg(feature = "native-runtime")]
impl MacroLookup for SnapshotMacros {
    fn get(&self, name: &str) -> Option<Arc<Macro>> {
        self.0.get(name).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_yaml::Value;

    fn sample_catalog() -> ProgramCatalog {
        let yaml = r#"
Game:
  name: Game
  items:
    Sword:
      name: Sword
      mask: ""
      stackmax: 1
      gridsize: [1, 1]
  coordinates:
    1920x1080:
      points:
        Spawn:
          name: Spawn
          x: 10
          y: 20
      searchareas:
        Arena:
          name: Arena
          leftx: 0
          topy: 0
          rightx: 100
          bottomy: 80
          rows: 4
          cols: 5
  atlases:
    Inventory:
      name: Inventory
      members:
        - {name: Arena, kind: search_area}
        - {name: Chest, kind: search_area}
      disabled:
        - {name: Chest, kind: search_area}
"#;
        let v: Value = serde_yaml::from_str(yaml).unwrap();
        let mut cat = ProgramCatalog::from_yaml_value(&v).unwrap();
        cat.set_resolution_key("1920x1080");
        cat
    }

    #[test]
    #[cfg(feature = "native-runtime")]
    fn catalog_resolver_resolves_point_and_area() {
        let cat = sample_catalog();
        assert_eq!(
            cat.lookup_atlas("Game", "Inventory").unwrap().members,
            vec![
                sqyre_domain::AtlasMemberId::search_area("Arena"),
                sqyre_domain::AtlasMemberId::search_area("Chest"),
            ]
        );
        let resolver = CatalogResolver((&cat).into());
        let m = Macro::new("t", 0, vec![]);
        assert_eq!(
            resolver
                .resolve_point(&CoordinateRef("Game~Spawn".into()), &m)
                .unwrap(),
            (10, 20)
        );
        assert_eq!(
            resolver
                .resolve_search_area(&CoordinateRef("Game~Arena".into()), &m)
                .unwrap(),
            (0, 0, 100, 80)
        );
        assert_eq!(
            resolver
                .member_grid("Game", &sqyre_domain::AtlasMemberId::search_area("Arena"))
                .unwrap(),
            (4, 5)
        );
        let arena_area = resolver
            .collection_area(&CoordinateRef("Game~Arena@1,1-1,1".into()), &m)
            .unwrap();
        assert_eq!(arena_area.bounds(), (0, 0, 100, 80));
        assert_eq!((arena_area.rows, arena_area.cols), (4, 5));
        assert_eq!(
            resolver.atlas_members("Game", "Inventory").unwrap(),
            vec![sqyre_domain::AtlasMemberId::search_area("Arena")]
        );
    }

    #[test]
    #[cfg(feature = "native-runtime")]
    fn catalog_icons_expose_item_meta() {
        let cat = sample_catalog();
        let icons = CatalogIcons((&cat).into());
        let meta = icons.item_meta("Game~Sword").expect("meta");
        assert_eq!(meta.name, "Sword");
        assert_eq!(meta.stack_max, 1);
    }

    #[test]
    #[cfg(feature = "native-runtime")]
    fn snapshot_macros_lookup() {
        let mut map = BTreeMap::new();
        map.insert("alpha".into(), Arc::new(Macro::new("alpha", 0, vec![])));
        let snap = SnapshotMacros(Arc::new(map));
        assert!(snap.get("alpha").is_some());
        assert!(snap.get("missing").is_none());
    }

    #[test]
    fn ensure_general_program_seeded_creates_general() {
        let mut cat = ProgramCatalog::default();
        cat.set_resolution_key("1920x1080");
        assert!(ensure_general_program_seeded(&mut cat));
        assert!(cat.get(sqyre_domain::GENERAL_PROGRAM).is_some());
        assert!(!ensure_general_program_seeded(&mut cat));
    }
}
