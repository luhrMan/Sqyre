//! Program catalog parsed from `db.yaml` programs section.

mod encode;
mod entity;
mod files;
mod monitor_seed;
mod mutate;
mod name_tag;
mod overlay_buttons;
mod parse;
mod read;
mod resolve;
mod seed_general;
mod types;
mod util;

pub(crate) use entity::{check_not_fixed, with_entity_type};
pub use entity::{CoordEntity, ProgramEntity};
pub use mutate::{merge_fs_warning, FsWarn};
pub use read::CatalogView;

pub use seed_general::ensure_general_program;
use sqyre_ports::DesktopRect;
pub use types::{
    ProgramAtlas, ProgramCatalog, ProgramData, ProgramItem, ProgramMask, ProgramPoint,
    ProgramSearchArea,
};
pub use util::{absolute_area_to_relative, absolute_point_to_relative, monitor_slot_for_point};

use crate::fs_name::confined_join_or_invalid;
use crate::{images_path, PersistError, Result};
use encode::*;
use parse::*;
use serde_yaml::Value;
use sqyre_domain::{EntityKind, ProgramEntityKind};
use std::path::PathBuf;
use util::*;

impl ProgramCatalog {
    pub fn from_yaml_value(programs: &Value) -> Result<Self> {
        let mut out = Self::default();
        let mapping = match programs {
            Value::Mapping(m) => m,
            Value::Null => return Ok(out),
            _ => {
                return Err(PersistError::InvalidShape(
                    "programs must be a mapping".into(),
                ))
            }
        };
        for (k, v) in mapping {
            let name = k
                .as_str()
                .ok_or_else(|| PersistError::InvalidShape("program key must be string".into()))?
                .to_string();
            out.programs.insert(name.clone(), parse_program(&name, v)?);
        }
        Ok(out)
    }

    pub fn set_images_root(&mut self, path: Option<PathBuf>) {
        self.images_root = path;
    }

    pub fn set_resolution_key(&mut self, key: impl Into<String>) {
        self.resolution_key = key.into();
        self.bump_generation();
    }

    pub fn resolution_key(&self) -> &str {
        if !self.resolution_key.is_empty() {
            return &self.resolution_key;
        }
        for p in self.programs.values() {
            if let Some(k) = p.points.keys().next() {
                return k.as_str();
            }
            if let Some(k) = p.search_areas.keys().next() {
                return k.as_str();
            }
            if let Some(k) = p.coord_scales.keys().next() {
                return k.as_str();
            }
        }
        ""
    }

    pub fn set_runtime_scale(&mut self, scale: f32) {
        self.runtime_scale = if scale > 0.0 { scale } else { 1.0 };
        self.bump_generation();
    }

    pub fn runtime_scale(&self) -> f32 {
        if self.runtime_scale > 0.0 {
            self.runtime_scale
        } else {
            1.0
        }
    }

    /// Live layout used to turn slot-relative coords into absolute desktop pixels.
    pub fn set_monitor_rects(&mut self, rects: Vec<DesktopRect>) {
        self.monitor_rects = rects;
        self.bump_generation();
    }

    pub fn monitor_rects(&self) -> &[DesktopRect] {
        &self.monitor_rects
    }

    /// Monotonic counter bumped when programs/entities change (or resolution key).
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub(crate) fn bump_generation(&mut self) {
        self.generation = self.generation.wrapping_add(1);
    }

    /// After a YAML/DB round-trip that rebuilt this catalog at generation 0, continue
    /// the prior counter so UI caches keyed on [`Self::generation`] invalidate.
    pub fn continue_generation_after_reload(&mut self, previous: u64) {
        self.generation = previous.wrapping_add(1);
    }

    pub fn get(&self, name: &str) -> Option<&ProgramData> {
        self.programs.get(name)
    }

    /// Macro tags selected while this program owns focus.
    ///
    /// The catalog key is always first. Extra tags from [`ProgramData::tags`]
    /// follow, without repeating the name.
    pub fn program_macro_tags(&self, program: &str) -> Vec<String> {
        self.get(program)
            .map(|data| name_tag::with_name(program, &data.tags))
            .unwrap_or_default()
    }

    pub fn program_names(&self) -> impl Iterator<Item = &String> {
        self.programs.keys()
    }

    fn images_root(&self) -> PathBuf {
        self.images_root.clone().unwrap_or_else(images_path)
    }

    pub fn icons_dir(&self, program: &str) -> PathBuf {
        self.files_dir(
            files::files_of(EntityKind::Of(ProgramEntityKind::Item)),
            program,
        )
    }

    /// Directory for saved Running-program (OS process) icons.
    pub fn process_icons_dir(&self) -> PathBuf {
        self.files_dir(files::files_of(EntityKind::Program), "")
    }

    /// PNG path for a catalog program's persisted process icon (`images/process/{program}.png`).
    ///
    /// Written when a Running program is bound so the icon still shows when that app is closed.
    pub fn process_icon_path(&self, program: &str) -> PathBuf {
        self.entity_file(files::files_of(EntityKind::Program), "", program)
    }

    fn screen_cap_dir(&self) -> PathBuf {
        self.images_root().join("ScreenCap")
    }

    /// `images/ScreenCap/trash/{program}` — deleted item icons land here.
    fn screen_cap_trash_dir(&self, program: &str) -> PathBuf {
        confined_join_or_invalid(&self.screen_cap_dir().join("trash"), program)
    }

    pub fn masks_dir(&self, program: &str) -> PathBuf {
        self.files_dir(
            files::files_of(EntityKind::Of(ProgramEntityKind::Mask)),
            program,
        )
    }

    pub fn search_areas_dir(&self, program: &str) -> PathBuf {
        let layout = files::files_of(EntityKind::Of(ProgramEntityKind::SearchArea));
        self.files_dir(layout, program)
    }

    /// Saved example image for a search area: `images/SearchAreas/{program}/{name}.png`.
    pub fn search_area_image_path(&self, program: &str, name: &str) -> PathBuf {
        let layout = files::files_of(EntityKind::Of(ProgramEntityKind::SearchArea));
        self.entity_file(layout, program, name)
    }

    pub fn mask_image_path(&self, program: &str, mask: &str) -> PathBuf {
        self.entity_file(
            files::files_of(EntityKind::Of(ProgramEntityKind::Mask)),
            program,
            mask,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_yaml::Mapping;
    use sqyre_domain::{
        AtlasMemberId, CoordinateRef, Macro, ProgramEntityKind, ScalarValue, TEMPORARY_PROGRAM,
    };

    /// Tempdir-backed catalog with program "Alpha" and one item.
    fn alpha_catalog_with_item(
        item_name: &str,
    ) -> (tempfile::TempDir, std::path::PathBuf, ProgramCatalog) {
        let root = tempfile::tempdir().unwrap();
        let images = root.path().join("images");
        let mut cat = ProgramCatalog::default();
        cat.set_images_root(Some(images.clone()));
        cat.create_program("Alpha").unwrap();
        cat.upsert_entity(
            "Alpha",
            ProgramItem {
                name: item_name.into(),
                ..Default::default()
            },
        )
        .unwrap();
        (root, images, cat)
    }

    fn catalog_yaml(yaml: &str) -> ProgramCatalog {
        let v: Value = serde_yaml::from_str(yaml).unwrap();
        ProgramCatalog::from_yaml_value(&v).unwrap()
    }

    /// Rename an entity and follow the rename inside the catalog, as every
    /// caller does.
    fn rename_and_follow(
        cat: &mut ProgramCatalog,
        kind: ProgramEntityKind,
        program: &str,
        old: &str,
        new: &str,
    ) {
        cat.rename_entity(kind, program, old, new).unwrap();
        sqyre_domain::RefHolder::follow(
            cat,
            &sqyre_domain::EntityChange::Renamed {
                target: sqyre_domain::EntityTarget::of(kind, program, old),
                new_name: new.into(),
            },
        );
    }

    /// Delete an entity and follow the delete inside the catalog.
    fn delete_and_follow(
        cat: &mut ProgramCatalog,
        kind: ProgramEntityKind,
        program: &str,
        name: &str,
    ) {
        cat.delete_entity(kind, program, name).unwrap();
        sqyre_domain::RefHolder::follow(
            cat,
            &sqyre_domain::EntityChange::Deleted(sqyre_domain::EntityTarget::of(
                kind, program, name,
            )),
        );
    }

    #[test]
    fn general_and_the_hub_cannot_be_renamed_or_deleted() {
        let mut cat = ProgramCatalog::default();
        crate::ensure_general_program(&mut cat, &[]).unwrap();
        let general = sqyre_domain::GENERAL_PROGRAM;
        let fixed = |r: Result<FsWarn>| matches!(r, Err(PersistError::Fixed { .. }));
        assert!(fixed(cat.rename_program(general, "Main")));
        assert!(fixed(cat.delete_program(general)));
        let hub = sqyre_domain::QUICK_ACCESS_HUB_NAME;
        let button = ProgramEntityKind::OverlayButton;
        assert!(fixed(cat.rename_entity(button, general, hub, "Farm")));
        assert!(fixed(cat.delete_entity(button, general, hub)));
        assert!(cat.get(general).unwrap().overlay_buttons.contains_key(hub));
        assert!(cat.rename_program(general, general).is_ok(), "not a rename");
    }

    #[test]
    fn a_rename_onto_a_member_folds_the_atlas_members() {
        let mut cat = ProgramCatalog::default();
        cat.create_program("Game").unwrap();
        cat.upsert_entity(
            "Game",
            ProgramAtlas {
                name: "Route".into(),
                members: vec![AtlasMemberId::point("Old"), AtlasMemberId::point("Taken")],
                ..Default::default()
            },
        )
        .unwrap();
        sqyre_domain::RefHolder::follow(
            &mut cat,
            &sqyre_domain::EntityChange::Renamed {
                target: sqyre_domain::EntityTarget::of(ProgramEntityKind::Point, "Game", "Old"),
                new_name: "Taken".into(),
            },
        );
        assert_eq!(
            cat.get("Game").unwrap().atlases["Route"].members,
            [AtlasMemberId::point("Taken")]
        );
    }

    #[test]
    fn parses_points_and_resolves() {
        let yaml = r#"
Schedule 1:
  name: Schedule 1
  items:
    Collect:
      name: Collect
      mask: ""
      stackmax: 0
      gridsize: [1, 2]
  coordinates:
    2560x1440:
      points:
        Spot:
          name: Spot
          x: 100
          y: 200
      searchareas:
        Box:
          name: Box
          leftx: 10
          topy: 20
          rightx: 30
          bottomy: 40
"#;
        let cat = catalog_yaml(yaml);
        let m = Macro::new("t", 0, vec![]);
        let (x, y) = cat
            .resolve_point(&CoordinateRef("Schedule 1~Spot".into()), &m)
            .unwrap();
        assert_eq!((x, y), (100, 200));
        let sa = cat
            .resolve_search_area(&CoordinateRef("Schedule 1~Box".into()), &m)
            .unwrap();
        assert_eq!(sa, (10, 20, 30, 40));
        assert_eq!(
            cat.resolve_overlay_xy("Schedule 1~Spot", (1.0, 2.0)),
            (100.0, 200.0)
        );
        assert_eq!(cat.resolve_overlay_xy("", (3.0, 4.0)), (3.0, 4.0));
        assert_eq!(
            cat.resolve_overlay_xy("missing~point", (5.0, 6.0)),
            (5.0, 6.0)
        );
    }

    #[test]
    fn resolves_point_arithmetic_expressions() {
        let yaml = r#"
general:
  name: general
  coordinates:
    2560x1440:
      points:
        Main Monitor Screen Top Middle:
          name: Main Monitor Screen Top Middle
          x: "2560+(1920/2)"
          y: "0+(10)"
"#;
        let cat = catalog_yaml(yaml);
        let m = Macro::new("t", 0, vec![]);
        let (x, y) = cat
            .resolve_point(
                &CoordinateRef("general~Main Monitor Screen Top Middle".into()),
                &m,
            )
            .unwrap();
        assert_eq!((x, y), (3520, 10));
    }

    #[test]
    fn roundtrip_preserves_masks_and_tags() {
        let yaml = r#"
Game:
  name: Game
  items:
    Potion:
      name: Potion
      mask: circle
      stackmax: 5
      gridsize: [2, 3]
      tags: [consumable, healing]
  coordinates:
    1920x1080:
      points:
        Spawn:
          name: Spawn
          x: 1
          y: 2
      searchareas:
        Box:
          name: Box
          leftx: 0
          topy: 0
          rightx: 10
          bottomy: 10
          rows: 2
          cols: 3
  masks:
    circle:
      name: circle
      shape: circle
      centerx: "50"
      centery: "50"
      base: ""
      height: ""
      radius: "10"
      inverse: true
"#;
        let previous: Value = serde_yaml::from_str(yaml).unwrap();
        let mut cat = ProgramCatalog::from_yaml_value(&previous).unwrap();
        assert_eq!(
            cat.get("Game").unwrap().items["Potion"].tags,
            vec!["consumable", "healing"]
        );

        cat.upsert_entity(
            "Game",
            ProgramPoint {
                name: "Spawn".into(),
                monitor: 1,
                x: ScalarValue::Int(10),
                y: ScalarValue::Int(20),
            },
        )
        .unwrap();

        let encoded = cat.to_yaml_value(&previous);
        let prog = encoded
            .as_mapping()
            .unwrap()
            .get(Value::String("Game".into()))
            .unwrap()
            .as_mapping()
            .unwrap();
        assert!(prog.contains_key(Value::String("masks".into())));
        assert!(!prog.contains_key(Value::String("collections".into())));
        let masks = prog.get(Value::String("masks".into())).unwrap();
        assert!(masks
            .as_mapping()
            .unwrap()
            .contains_key(Value::String("circle".into())));

        let reparsed = ProgramCatalog::from_yaml_value(&encoded).unwrap();
        let item = &reparsed.get("Game").unwrap().items["Potion"];
        assert_eq!(item.tags, vec!["consumable", "healing"]);
        assert_eq!(item.mask, "circle");
        let pt = &reparsed.get("Game").unwrap().points["1920x1080"]["Spawn"];
        assert_eq!(pt.x, ScalarValue::Int(10));
        assert_eq!(pt.y, ScalarValue::Int(20));
        let mask = &reparsed.get("Game").unwrap().masks["circle"];
        assert_eq!(mask.shape, sqyre_domain::MaskShape::Circle);
        assert!(mask.inverse);
        assert_eq!(mask.radius, "10");
        let area = &reparsed.get("Game").unwrap().search_areas["1920x1080"]["Box"];
        assert_eq!(area.name, "Box");
        assert_eq!((area.rows, area.cols), (2, 3));
    }

    #[test]
    fn resolve_collection_cell_range() {
        let yaml = r#"
Demo:
  name: Demo
  items: {}
  coordinates:
    1920x1080:
      points: {}
      searchareas:
        inv:
          name: inv
          leftx: 0
          topy: 0
          rightx: 100
          bottomy: 100
          rows: 2
          cols: 2
  masks: {}
"#;
        let cat = catalog_yaml(yaml);
        let m = Macro::new("t", 0, vec![]);
        let rect = cat
            .resolve_search_area(&CoordinateRef("Demo~inv@1,1-1,1".into()), &m)
            .unwrap();
        assert_eq!(rect, (0, 0, 50, 50));
        let center = cat
            .resolve_point(&CoordinateRef("Demo~inv@1,1-1,1".into()), &m)
            .unwrap();
        assert_eq!(center, (25, 25));
        let sparse_box = cat
            .resolve_search_area(&CoordinateRef("Demo~inv@1,1+2,2".into()), &m)
            .unwrap();
        assert_eq!(sparse_box, (0, 0, 100, 100));
        let sparse_point = cat
            .resolve_point(&CoordinateRef("Demo~inv@1,1+2,2".into()), &m)
            .unwrap();
        assert_eq!(sparse_point, (25, 25));
    }

    #[test]
    fn atlas_roundtrip_and_member_cascade() {
        let yaml = r#"
Game:
  name: Game
  items: {}
  coordinates:
    1920x1080:
      points:
        Mark:
          name: Mark
          x: 4
          y: 5
      searchareas:
        BagArea:
          name: BagArea
          leftx: 0
          topy: 0
          rightx: 100
          bottomy: 100
          rows: 2
          cols: 2
        EquipArea:
          name: EquipArea
          leftx: 120
          topy: 0
          rightx: 220
          bottomy: 100
          rows: 2
          cols: 2
  masks: {}
  atlases:
    Inventory:
      name: Inventory
      members:
        - {name: BagArea, kind: search_area}
        - {name: EquipArea, kind: search_area}
        - {name: Mark, kind: point}
      disabled:
        - {name: EquipArea, kind: search_area}
        - {name: NotAMember, kind: search_area}
"#;
        let mut cat = catalog_yaml(yaml);
        let atlas = cat.entity::<ProgramAtlas>("Game", "", "Inventory").unwrap();
        assert_eq!(
            atlas.members,
            vec![
                AtlasMemberId::search_area("BagArea"),
                AtlasMemberId::search_area("EquipArea"),
                AtlasMemberId::point("Mark"),
            ]
        );
        assert_eq!(
            atlas.disabled,
            vec![AtlasMemberId::search_area("EquipArea")]
        );
        assert_eq!(
            atlas.enabled_members(),
            vec![
                AtlasMemberId::search_area("BagArea"),
                AtlasMemberId::point("Mark"),
            ]
        );

        let encoded = cat.to_yaml_value(&Value::Mapping(Mapping::new()));
        let reparsed = ProgramCatalog::from_yaml_value(&encoded).unwrap();
        let atlas = reparsed
            .entity::<ProgramAtlas>("Game", "", "Inventory")
            .unwrap();
        assert_eq!(atlas.name, "Inventory");
        assert_eq!(
            atlas.members,
            vec![
                AtlasMemberId::search_area("BagArea"),
                AtlasMemberId::search_area("EquipArea"),
                AtlasMemberId::point("Mark"),
            ]
        );
        assert_eq!(
            atlas.disabled,
            vec![AtlasMemberId::search_area("EquipArea")]
        );

        rename_and_follow(
            &mut cat,
            ProgramEntityKind::SearchArea,
            "Game",
            "BagArea",
            "Satchel",
        );
        assert_eq!(
            cat.entity::<ProgramAtlas>("Game", "", "Inventory")
                .unwrap()
                .members,
            vec![
                AtlasMemberId::search_area("Satchel"),
                AtlasMemberId::search_area("EquipArea"),
                AtlasMemberId::point("Mark"),
            ]
        );
        assert!(cat.get("Game").unwrap().search_areas["1920x1080"].contains_key("Satchel"));

        rename_and_follow(
            &mut cat,
            ProgramEntityKind::SearchArea,
            "Game",
            "EquipArea",
            "GearArea",
        );
        assert_eq!(
            cat.entity::<ProgramAtlas>("Game", "", "Inventory")
                .unwrap()
                .members,
            vec![
                AtlasMemberId::search_area("Satchel"),
                AtlasMemberId::search_area("GearArea"),
                AtlasMemberId::point("Mark"),
            ]
        );
        assert_eq!(
            cat.entity::<ProgramAtlas>("Game", "", "Inventory")
                .unwrap()
                .disabled,
            vec![AtlasMemberId::search_area("GearArea")]
        );

        delete_and_follow(&mut cat, ProgramEntityKind::SearchArea, "Game", "GearArea");
        assert_eq!(
            cat.entity::<ProgramAtlas>("Game", "", "Inventory")
                .unwrap()
                .members,
            vec![
                AtlasMemberId::search_area("Satchel"),
                AtlasMemberId::point("Mark"),
            ]
        );
        assert!(cat
            .entity::<ProgramAtlas>("Game", "", "Inventory")
            .unwrap()
            .disabled
            .is_empty());
    }

    #[test]
    fn resolve_remaps_by_resolution_ratio() {
        let yaml = r#"
Game:
  name: Game
  coordinates:
    1920x1080:
      scale: 1.0
      points:
        Spot:
          name: Spot
          x: 192
          y: 108
      searchareas:
        Box:
          name: Box
          leftx: 0
          topy: 0
          rightx: 192
          bottomy: 108
"#;
        let mut cat = catalog_yaml(yaml);
        cat.set_resolution_key("2560x1440");
        cat.set_runtime_scale(1.0);
        let m = Macro::new("t", 0, vec![]);
        let (x, y) = cat
            .resolve_point(&CoordinateRef("Game~Spot".into()), &m)
            .unwrap();
        // Monitor-relative: no primary WxH remap — only DPI (scale 1.0 → unchanged).
        assert_eq!((x, y), (192, 108));
        let sa = cat
            .resolve_search_area(&CoordinateRef("Game~Box".into()), &m)
            .unwrap();
        assert_eq!(sa, (0, 0, 192, 108));
    }

    #[test]
    fn resolve_remaps_by_dpi_scale() {
        let yaml = r#"
Game:
  name: Game
  coordinates:
    1920x1080:
      scale: 1.0
      points:
        Spot:
          name: Spot
          x: 100
          y: 200
"#;
        let mut cat = catalog_yaml(yaml);
        cat.set_resolution_key("1920x1080");
        cat.set_runtime_scale(1.5);
        let m = Macro::new("t", 0, vec![]);
        let (x, y) = cat
            .resolve_point(&CoordinateRef("Game~Spot".into()), &m)
            .unwrap();
        assert_eq!((x, y), (150, 300));
    }

    #[test]
    fn resolve_skips_remap_for_runtime_var_refs() {
        // Image Search Reference style: live screen pixels must not be DPI-scaled.
        let yaml = r#"
General:
  name: General
  coordinates:
    1920x1080:
      scale: 1.0
      points:
        Image Search Reference:
          name: Image Search Reference
          x: "{foundX}"
          y: "{foundY}"
"#;
        let mut cat = catalog_yaml(yaml);
        cat.set_resolution_key("1920x1080");
        cat.set_runtime_scale(1.5);
        let mut m = Macro::new("t", 0, vec![]);
        m.variables.set("foundX", ScalarValue::Int(500));
        m.variables.set("foundY", ScalarValue::Int(400));
        let (x, y) = cat
            .resolve_point(&CoordinateRef("General~Image Search Reference".into()), &m)
            .unwrap();
        assert_eq!((x, y), (500, 400));
    }

    #[test]
    fn resolve_remaps_resolution_and_scale() {
        let yaml = r#"
Game:
  name: Game
  coordinates:
    1920x1080:
      scale: 1.0
      points:
        Spot:
          name: Spot
          x: 100
          y: 50
"#;
        let mut cat = catalog_yaml(yaml);
        cat.set_resolution_key("2560x1440");
        cat.set_runtime_scale(1.5);
        let m = Macro::new("t", 0, vec![]);
        let (x, y) = cat
            .resolve_point(&CoordinateRef("Game~Spot".into()), &m)
            .unwrap();
        // Monitor-relative: DPI only — 100 * 1.5 = 150 (no WxH term).
        assert_eq!((x, y), (150, 75));
    }

    #[test]
    fn resolve_same_bucket_identity() {
        let yaml = r#"
Game:
  name: Game
  coordinates:
    1920x1080:
      scale: 1.0
      points:
        Spot:
          name: Spot
          x: 100
          y: 200
"#;
        let mut cat = catalog_yaml(yaml);
        cat.set_resolution_key("1920x1080");
        cat.set_runtime_scale(1.0);
        let m = Macro::new("t", 0, vec![]);
        let (x, y) = cat
            .resolve_point(&CoordinateRef("Game~Spot".into()), &m)
            .unwrap();
        assert_eq!((x, y), (100, 200));
    }

    #[test]
    fn upsert_stamps_bucket_scale() {
        let mut cat = ProgramCatalog::default();
        cat.set_resolution_key("1920x1080");
        cat.set_runtime_scale(1.25);
        cat.create_program("Demo").unwrap();
        cat.upsert_entity(
            "Demo",
            ProgramPoint {
                name: "A".into(),
                monitor: 1,
                x: ScalarValue::Int(1),
                y: ScalarValue::Int(2),
            },
        )
        .unwrap();
        let scale = cat.get("Demo").unwrap().coord_scales["1920x1080"];
        assert!((scale - 1.25).abs() < f32::EPSILON);
        let encoded = cat.to_yaml_value(&Value::Null);
        let reparsed = ProgramCatalog::from_yaml_value(&encoded).unwrap();
        let scale2 = reparsed.get("Demo").unwrap().coord_scales["1920x1080"];
        assert!((scale2 - 1.25).abs() < f32::EPSILON);
    }

    #[test]
    fn upsert_point_creates_fresh_resolution_bucket() {
        let mut cat = ProgramCatalog::default();
        cat.set_resolution_key("1920x1080");
        cat.create_program("Demo").unwrap();
        assert!(cat.get("Demo").unwrap().points.contains_key("1920x1080"));
        cat.set_resolution_key("3440x1440");
        cat.upsert_entity(
            "Demo",
            ProgramPoint {
                name: "Ultra".into(),
                monitor: 1,
                x: ScalarValue::Int(10),
                y: ScalarValue::Int(20),
            },
        )
        .unwrap();
        let p = cat.get("Demo").unwrap();
        assert!(p.points.contains_key("3440x1440"));
        assert!(p.points["3440x1440"].contains_key("Ultra"));
        assert!(p.search_areas.contains_key("3440x1440"));
        assert!(p.coord_scales.contains_key("3440x1440"));
    }

    #[test]
    fn create_rename_delete_program() {
        let mut cat = ProgramCatalog::default();
        cat.set_resolution_key("2560x1440");
        cat.create_program("Alpha").unwrap();
        assert!(cat.get("Alpha").is_some());
        cat.rename_program("Alpha", "Beta").unwrap();
        assert!(cat.get("Alpha").is_none());
        assert_eq!(cat.get("Beta").unwrap().name, "Beta");
        cat.delete_program("Beta").unwrap();
        assert!(cat.get("Beta").is_none());
    }

    #[test]
    fn rename_program_moves_asset_dirs() {
        let (_root, _images, mut cat) = alpha_catalog_with_item("Potion");

        let icons_old = cat.icons_dir("Alpha");
        let masks_old = cat.masks_dir("Alpha");
        let cols_old = cat.search_areas_dir("Alpha");
        std::fs::create_dir_all(&icons_old).unwrap();
        std::fs::create_dir_all(&masks_old).unwrap();
        std::fs::create_dir_all(&cols_old).unwrap();
        std::fs::write(icons_old.join("Potion.png"), b"icon").unwrap();
        std::fs::write(icons_old.join("Potion~Alt.png"), b"alt").unwrap();
        std::fs::write(masks_old.join("circle.png"), b"mask").unwrap();
        std::fs::write(cols_old.join("Bag.png"), b"col").unwrap();

        cat.rename_program("Alpha", "Beta").unwrap();

        assert!(!icons_old.exists());
        assert!(!masks_old.exists());
        assert!(!cols_old.exists());
        let icons_new = cat.icons_dir("Beta");
        assert_eq!(
            std::fs::read(icons_new.join("Potion.png")).unwrap(),
            b"icon"
        );
        assert_eq!(
            std::fs::read(icons_new.join("Potion~Alt.png")).unwrap(),
            b"alt"
        );
        assert_eq!(
            std::fs::read(cat.masks_dir("Beta").join("circle.png")).unwrap(),
            b"mask"
        );
        assert_eq!(
            std::fs::read(cat.search_areas_dir("Beta").join("Bag.png")).unwrap(),
            b"col"
        );
        // Items stay under the renamed program entry (names unchanged).
        assert!(cat.get("Beta").unwrap().items.contains_key("Potion"));
    }

    #[test]
    fn delete_item_moves_icons_to_screencap_trash() {
        let (_root, _images, mut cat) = alpha_catalog_with_item("Potion");

        let icons = cat.icons_dir("Alpha");
        std::fs::create_dir_all(&icons).unwrap();
        std::fs::write(icons.join("Potion.png"), b"legacy").unwrap();
        std::fs::write(icons.join("Potion~Original.png"), b"orig").unwrap();
        std::fs::write(icons.join("Potion~Alt.png"), b"alt").unwrap();
        std::fs::write(icons.join("Other~Original.png"), b"keep").unwrap();

        cat.delete_entity(ProgramEntityKind::Item, "Alpha", "Potion")
            .unwrap();

        assert!(!cat.get("Alpha").unwrap().items.contains_key("Potion"));
        assert!(!icons.join("Potion.png").exists());
        assert!(!icons.join("Potion~Original.png").exists());
        assert!(!icons.join("Potion~Alt.png").exists());
        assert_eq!(
            std::fs::read(icons.join("Other~Original.png")).unwrap(),
            b"keep"
        );
        let trash = cat.screen_cap_trash_dir("Alpha");
        assert_eq!(std::fs::read(trash.join("Potion.png")).unwrap(), b"legacy");
        assert_eq!(
            std::fs::read(trash.join("Potion~Original.png")).unwrap(),
            b"orig"
        );
        assert_eq!(std::fs::read(trash.join("Potion~Alt.png")).unwrap(), b"alt");
    }

    #[test]
    fn delete_item_trashed_icons_do_not_overwrite() {
        let (_root, _images, mut cat) = alpha_catalog_with_item("Potion");

        let icons = cat.icons_dir("Alpha");
        let trash = cat.screen_cap_trash_dir("Alpha");
        std::fs::create_dir_all(&icons).unwrap();
        std::fs::create_dir_all(&trash).unwrap();
        std::fs::write(icons.join("Potion~Original.png"), b"new").unwrap();
        std::fs::write(trash.join("Potion~Original.png"), b"old").unwrap();

        cat.delete_entity(ProgramEntityKind::Item, "Alpha", "Potion")
            .unwrap();

        assert_eq!(
            std::fs::read(trash.join("Potion~Original.png")).unwrap(),
            b"old"
        );
        assert_eq!(
            std::fs::read(trash.join("Potion~Original_2.png")).unwrap(),
            b"new"
        );
    }

    #[test]
    fn delete_item_not_found_returns_err() {
        let mut cat = ProgramCatalog::default();
        cat.create_program("Alpha").unwrap();
        let err = cat
            .delete_entity(ProgramEntityKind::Item, "Alpha", "Missing")
            .unwrap_err();
        assert!(
            matches!(
                &err,
                PersistError::EntityNotFound { kind: sqyre_domain::EntityKind::Of(ProgramEntityKind::Item), name } if name == "Missing"
            ),
            "{err:?}"
        );
        assert_eq!(err.to_string(), "not found: item \"Missing\"");
        let err = cat
            .delete_entity(ProgramEntityKind::Item, "NoProg", "Potion")
            .unwrap_err();
        assert!(
            err.to_string().contains("not found"),
            "expected program not-found, got {err}"
        );
    }

    #[test]
    fn rename_item_moves_icon_files() {
        let (_root, _images, mut cat) = alpha_catalog_with_item("Potion");

        let icons = cat.icons_dir("Alpha");
        std::fs::create_dir_all(&icons).unwrap();
        std::fs::write(icons.join("Potion.png"), b"legacy").unwrap();
        std::fs::write(icons.join("Potion~Original.png"), b"orig").unwrap();
        std::fs::write(icons.join("Potion~Alt.png"), b"alt").unwrap();
        std::fs::write(icons.join("Other~Original.png"), b"keep").unwrap();

        cat.rename_entity(ProgramEntityKind::Item, "Alpha", "Potion", "Elixir")
            .unwrap();

        assert!(!cat.get("Alpha").unwrap().items.contains_key("Potion"));
        assert!(cat.get("Alpha").unwrap().items.contains_key("Elixir"));
        assert!(!icons.join("Potion.png").exists());
        assert!(!icons.join("Potion~Original.png").exists());
        assert!(!icons.join("Potion~Alt.png").exists());
        assert_eq!(std::fs::read(icons.join("Elixir.png")).unwrap(), b"legacy");
        assert_eq!(
            std::fs::read(icons.join("Elixir~Original.png")).unwrap(),
            b"orig"
        );
        assert_eq!(std::fs::read(icons.join("Elixir~Alt.png")).unwrap(), b"alt");
        assert_eq!(
            std::fs::read(icons.join("Other~Original.png")).unwrap(),
            b"keep"
        );
    }

    #[test]
    fn overwrite_rename_item_leaves_only_source_icons() {
        // Mirrors Data Editor overwrite-rename: delete target, then rename source.
        let root = tempfile::tempdir().unwrap();
        let images = root.path().join("images");
        let mut cat = ProgramCatalog::default();
        cat.set_images_root(Some(images.clone()));
        cat.create_program("Alpha").unwrap();
        for name in ["Source", "Target"] {
            cat.upsert_entity(
                "Alpha",
                ProgramItem {
                    name: name.into(),
                    ..Default::default()
                },
            )
            .unwrap();
        }

        let icons = cat.icons_dir("Alpha");
        std::fs::create_dir_all(&icons).unwrap();
        std::fs::write(icons.join("Source.png"), b"src-legacy").unwrap();
        std::fs::write(icons.join("Source~Original.png"), b"src-orig").unwrap();
        std::fs::write(icons.join("Target.png"), b"tgt-legacy").unwrap();
        std::fs::write(icons.join("Target~Alt.png"), b"tgt-alt").unwrap();
        std::fs::write(icons.join("Other~Keep.png"), b"keep").unwrap();

        cat.delete_entity(ProgramEntityKind::Item, "Alpha", "Target")
            .unwrap();
        cat.rename_entity(ProgramEntityKind::Item, "Alpha", "Source", "Target")
            .unwrap();

        assert!(!cat.get("Alpha").unwrap().items.contains_key("Source"));
        assert!(cat.get("Alpha").unwrap().items.contains_key("Target"));
        assert_eq!(
            std::fs::read(icons.join("Target.png")).unwrap(),
            b"src-legacy"
        );
        assert_eq!(
            std::fs::read(icons.join("Target~Original.png")).unwrap(),
            b"src-orig"
        );
        assert!(!icons.join("Target~Alt.png").exists());
        assert!(!icons.join("Source.png").exists());
        assert!(!icons.join("Source~Original.png").exists());
        assert_eq!(
            std::fs::read(icons.join("Other~Keep.png")).unwrap(),
            b"keep"
        );
        let trash = cat.screen_cap_trash_dir("Alpha");
        assert_eq!(
            std::fs::read(trash.join("Target.png")).unwrap(),
            b"tgt-legacy"
        );
        assert_eq!(
            std::fs::read(trash.join("Target~Alt.png")).unwrap(),
            b"tgt-alt"
        );
    }

    #[test]
    fn rename_item_icon_files_replace_existing_dest() {
        // Dest PNGs without a map entry (or leftover after a failed clear) must
        // not block rename — overwrite always leaves the source bytes.
        let (_root, _images, mut cat) = alpha_catalog_with_item("Source");

        let icons = cat.icons_dir("Alpha");
        std::fs::create_dir_all(&icons).unwrap();
        std::fs::write(icons.join("Source~Original.png"), b"from-source").unwrap();
        std::fs::write(icons.join("Target~Original.png"), b"orphan-dest").unwrap();

        cat.rename_entity(ProgramEntityKind::Item, "Alpha", "Source", "Target")
            .unwrap();

        assert_eq!(
            std::fs::read(icons.join("Target~Original.png")).unwrap(),
            b"from-source"
        );
        assert!(!icons.join("Source~Original.png").exists());
    }

    #[test]
    fn mutation_rejects_invalid_entity_names() {
        fn assert_invalid_name(err: crate::PersistError, context: &str) {
            let msg = err.to_string();
            assert!(
                msg.contains("name")
                    || msg.contains("empty")
                    || msg.contains("forbidden")
                    || msg.contains("reserved"),
                "{context}: expected invalid-name message, got {msg}"
            );
        }

        let mut cat = ProgramCatalog::default();
        for bad in ["", "../escape", "a/b", "con"] {
            assert_invalid_name(
                cat.create_program(bad).unwrap_err(),
                &format!("create_program({bad:?})"),
            );
        }
        cat.create_program("Alpha").unwrap();
        assert_invalid_name(
            cat.upsert_entity(
                "Alpha",
                ProgramItem {
                    name: "../bad".into(),
                    ..Default::default()
                },
            )
            .unwrap_err(),
            "upsert_item",
        );
        cat.upsert_entity(
            "Alpha",
            ProgramItem {
                name: "Potion".into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_invalid_name(
            cat.rename_entity(ProgramEntityKind::Item, "Alpha", "Potion", "../x")
                .unwrap_err(),
            "rename_item",
        );
        cat.upsert_entity(
            "Alpha",
            ProgramMask {
                name: "circle".into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_invalid_name(
            cat.rename_entity(ProgramEntityKind::Mask, "Alpha", "circle", "")
                .unwrap_err(),
            "rename_mask",
        );
        cat.upsert_entity(
            "Alpha",
            ProgramSearchArea {
                name: "Bag".into(),
                ..Default::default()
            },
        )
        .unwrap();
        assert_invalid_name(
            cat.rename_entity(ProgramEntityKind::SearchArea, "Alpha", "Bag", "a/b")
                .unwrap_err(),
            "rename_search_area",
        );
        assert!(cat.get("Alpha").unwrap().items.contains_key("Potion"));
        assert!(cat.get("Alpha").unwrap().masks.contains_key("circle"));
        assert!(cat
            .get("Alpha")
            .unwrap()
            .search_areas
            .values()
            .any(|bucket| bucket.contains_key("Bag")));
    }

    #[test]
    fn create_program_and_rename_item_reject_conflict() {
        let mut cat = ProgramCatalog::default();
        cat.create_program("Alpha").unwrap();
        let err = cat.create_program("Alpha").unwrap_err();
        assert!(
            err.to_string().contains("already exists"),
            "expected conflict, got {err}"
        );
        for name in ["Potion", "Elixir"] {
            cat.upsert_entity(
                "Alpha",
                ProgramItem {
                    name: name.into(),
                    ..Default::default()
                },
            )
            .unwrap();
        }
        let err = cat
            .rename_entity(ProgramEntityKind::Item, "Alpha", "Potion", "Elixir")
            .unwrap_err();
        assert!(
            matches!(
                &err,
                PersistError::EntityExists { kind: sqyre_domain::EntityKind::Of(ProgramEntityKind::Item), name } if name == "Elixir"
            ),
            "{err:?}"
        );
        assert!(cat.get("Alpha").unwrap().items.contains_key("Potion"));
        assert!(cat.get("Alpha").unwrap().items.contains_key("Elixir"));
    }

    #[test]
    fn delete_preview_reports_what_a_delete_clears_and_changes_nothing() {
        let mut cat = ProgramCatalog::default();
        cat.set_resolution_key("1920x1080");
        cat.create_program("Game").unwrap();
        cat.upsert_entity(
            "Game",
            ProgramAtlas {
                name: "Route".into(),
                members: vec![sqyre_domain::AtlasMemberId::point("Spot")],
                ..Default::default()
            },
        )
        .unwrap();
        let mut btn = crate::OverlayButtonConfig::new("Farm", "");
        btn.point = "Game~Spot".into();
        cat.upsert_entity("Game", btn).unwrap();

        let change = sqyre_domain::EntityChange::Deleted(sqyre_domain::EntityTarget::of(
            ProgramEntityKind::Point,
            "Game",
            "Spot",
        ));
        let lines: Vec<String> = sqyre_domain::RefHolder::preview(&cat, &change)
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(
            lines,
            [
                "atlas “Route” in Game — member point “Spot”",
                "overlay button “Farm” in Game — point",
            ]
        );
        let game = cat.get("Game").unwrap();
        assert_eq!(
            game.atlases["Route"].members.len(),
            1,
            "the catalog is untouched"
        );
        assert_eq!(game.overlay_buttons["Farm"].point, "Game~Spot");
    }

    #[test]
    fn has_entity_tracks_every_kind_through_rename_and_delete() {
        // Item and mask follow-ups touch `images/`; keep them in a temp data dir.
        let dir = tempfile::tempdir().unwrap();
        crate::paths::with_sqyre_dir_override(dir.path().to_path_buf(), || {
            let mut cat = ProgramCatalog::default();
            cat.create_program("Alpha").unwrap();
            cat.upsert_entity(
                "Alpha",
                ProgramItem {
                    name: "a".into(),
                    ..Default::default()
                },
            )
            .unwrap();
            cat.upsert_entity(
                "Alpha",
                ProgramPoint {
                    name: "a".into(),
                    ..Default::default()
                },
            )
            .unwrap();
            cat.upsert_entity(
                "Alpha",
                ProgramSearchArea {
                    name: "a".into(),
                    ..Default::default()
                },
            )
            .unwrap();
            cat.upsert_entity(
                "Alpha",
                ProgramMask {
                    name: "a".into(),
                    ..Default::default()
                },
            )
            .unwrap();
            cat.upsert_entity(
                "Alpha",
                ProgramAtlas {
                    name: "a".into(),
                    ..Default::default()
                },
            )
            .unwrap();
            cat.upsert_entity("Alpha", crate::OverlayButtonConfig::new("a", ""))
                .unwrap();
            for kind in ProgramEntityKind::ALL {
                assert!(cat.has_entity(kind, "Alpha", "a"), "{kind}");
                assert_eq!(
                    cat.rename_entity(kind, "Alpha", "a", " b ").unwrap(),
                    None,
                    "{kind}"
                );
                assert!(!cat.has_entity(kind, "Alpha", "a"), "{kind}");
                assert!(cat.has_entity(kind, "Alpha", "b"), "{kind}");
                assert_eq!(
                    cat.delete_entity(kind, "Alpha", "b").unwrap(),
                    None,
                    "{kind}"
                );
                assert!(!cat.has_entity(kind, "Alpha", "b"), "{kind}");
            }
            assert!(!cat.has_entity(ProgramEntityKind::Item, "NoProg", "a"));
        });
    }

    #[test]
    fn upsert_search_area_keeps_at_least_one_row_and_column() {
        let mut cat = ProgramCatalog::default();
        cat.create_program("Alpha").unwrap();
        cat.upsert_entity(
            "Alpha",
            ProgramSearchArea {
                name: "s".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let res = cat.default_resolution_key();
        let area = &cat.get("Alpha").unwrap().search_areas[&res]["s"];
        assert_eq!((area.rows, area.cols), (1, 1));
    }

    #[test]
    fn delete_and_rename_reject_not_found() {
        let mut cat = ProgramCatalog::default();
        cat.create_program("Alpha").unwrap();
        for (label, err) in [
            (
                "delete_item",
                cat.delete_entity(ProgramEntityKind::Item, "Alpha", "Missing")
                    .unwrap_err(),
            ),
            (
                "delete_mask",
                cat.delete_entity(ProgramEntityKind::Mask, "Alpha", "Missing")
                    .unwrap_err(),
            ),
            (
                "delete_search_area",
                cat.delete_entity(ProgramEntityKind::SearchArea, "Alpha", "Missing")
                    .unwrap_err(),
            ),
            (
                "rename_item",
                cat.rename_entity(ProgramEntityKind::Item, "Alpha", "Missing", "X")
                    .unwrap_err(),
            ),
            (
                "rename_mask",
                cat.rename_entity(ProgramEntityKind::Mask, "Alpha", "Missing", "X")
                    .unwrap_err(),
            ),
            (
                "rename_search_area",
                cat.rename_entity(ProgramEntityKind::SearchArea, "Alpha", "Missing", "X")
                    .unwrap_err(),
            ),
            ("delete_program", cat.delete_program("NoProg").unwrap_err()),
            (
                "rename_program",
                cat.rename_program("NoProg", "X").unwrap_err(),
            ),
        ] {
            assert!(
                err.to_string().contains("not found"),
                "{label}: expected not-found, got {err}"
            );
        }
    }

    #[test]
    fn rename_and_delete_mask_cascade_png_files() {
        let root = tempfile::tempdir().unwrap();
        let images = root.path().join("images");
        let mut cat = ProgramCatalog::default();
        cat.set_images_root(Some(images.clone()));
        cat.create_program("Alpha").unwrap();
        cat.upsert_entity(
            "Alpha",
            ProgramMask {
                name: "circle".into(),
                ..Default::default()
            },
        )
        .unwrap();
        cat.upsert_entity(
            "Alpha",
            ProgramItem {
                name: "Potion".into(),
                mask: "circle".into(),
                ..Default::default()
            },
        )
        .unwrap();
        cat.upsert_entity(
            "Alpha",
            ProgramMask {
                name: "keep".into(),
                ..Default::default()
            },
        )
        .unwrap();

        let masks = cat.masks_dir("Alpha");
        std::fs::create_dir_all(&masks).unwrap();
        std::fs::write(masks.join("circle.png"), b"mask-bytes").unwrap();
        std::fs::write(masks.join("keep.png"), b"keep-bytes").unwrap();

        rename_and_follow(&mut cat, ProgramEntityKind::Mask, "Alpha", "circle", "ring");
        assert!(!masks.join("circle.png").exists());
        assert_eq!(
            std::fs::read(masks.join("ring.png")).unwrap(),
            b"mask-bytes"
        );
        assert_eq!(cat.get("Alpha").unwrap().items["Potion"].mask, "ring");
        assert!(cat.get("Alpha").unwrap().masks.contains_key("ring"));
        assert!(!cat.get("Alpha").unwrap().masks.contains_key("circle"));

        delete_and_follow(&mut cat, ProgramEntityKind::Mask, "Alpha", "ring");
        assert!(!masks.join("ring.png").exists());
        assert_eq!(
            std::fs::read(masks.join("keep.png")).unwrap(),
            b"keep-bytes"
        );
        assert!(!cat.get("Alpha").unwrap().masks.contains_key("ring"));
        assert!(cat.get("Alpha").unwrap().items["Potion"].mask.is_empty());
    }

    #[test]
    fn rename_and_delete_search_area_cascade_png_and_atlas() {
        let root = tempfile::tempdir().unwrap();
        let images = root.path().join("images");
        let mut cat = ProgramCatalog::default();
        cat.set_images_root(Some(images.clone()));
        cat.create_program("Alpha").unwrap();
        cat.upsert_entity(
            "Alpha",
            ProgramSearchArea {
                name: "Bag".into(),
                rows: 2,
                cols: 2,
                ..Default::default()
            },
        )
        .unwrap();
        cat.upsert_entity(
            "Alpha",
            ProgramSearchArea {
                name: "Keep".into(),
                ..Default::default()
            },
        )
        .unwrap();
        cat.upsert_entity(
            "Alpha",
            ProgramAtlas {
                name: "Inv".into(),
                members: vec![
                    AtlasMemberId::search_area("Bag"),
                    AtlasMemberId::search_area("Keep"),
                ],
                disabled: vec![AtlasMemberId::search_area("Bag")],
            },
        )
        .unwrap();

        let cols = cat.search_areas_dir("Alpha");
        std::fs::create_dir_all(&cols).unwrap();
        std::fs::write(cols.join("Bag.png"), b"bag-bytes").unwrap();
        std::fs::write(cols.join("Keep.png"), b"keep-bytes").unwrap();

        rename_and_follow(
            &mut cat,
            ProgramEntityKind::SearchArea,
            "Alpha",
            "Bag",
            "Satchel",
        );
        assert!(!cols.join("Bag.png").exists());
        assert_eq!(
            std::fs::read(cols.join("Satchel.png")).unwrap(),
            b"bag-bytes"
        );
        assert_eq!(
            cat.entity::<ProgramAtlas>("Alpha", "", "Inv")
                .unwrap()
                .members,
            vec![
                AtlasMemberId::search_area("Satchel"),
                AtlasMemberId::search_area("Keep"),
            ]
        );
        assert_eq!(
            cat.entity::<ProgramAtlas>("Alpha", "", "Inv")
                .unwrap()
                .disabled,
            vec![AtlasMemberId::search_area("Satchel")]
        );

        delete_and_follow(&mut cat, ProgramEntityKind::SearchArea, "Alpha", "Satchel");
        assert!(!cols.join("Satchel.png").exists());
        assert_eq!(std::fs::read(cols.join("Keep.png")).unwrap(), b"keep-bytes");
        assert_eq!(
            cat.entity::<ProgramAtlas>("Alpha", "", "Inv")
                .unwrap()
                .members,
            vec![AtlasMemberId::search_area("Keep")]
        );
        assert!(cat
            .entity::<ProgramAtlas>("Alpha", "", "Inv")
            .unwrap()
            .disabled
            .is_empty());
        assert!(!cat
            .get("Alpha")
            .unwrap()
            .search_areas
            .values()
            .any(|bucket| bucket.contains_key("Satchel")));
    }

    #[test]
    fn rename_program_reports_fs_warning_when_asset_dir_blocked() {
        let root = tempfile::tempdir().unwrap();
        let images = root.path().join("images");
        let mut cat = ProgramCatalog::default();
        cat.set_images_root(Some(images.clone()));
        cat.create_program("Alpha").unwrap();

        let icons_old = cat.icons_dir("Alpha");
        std::fs::create_dir_all(&icons_old).unwrap();
        std::fs::write(icons_old.join("keep.png"), b"icon").unwrap();
        // A file where the destination dir should be blocks clear via remove_dir_all;
        // rename is skipped when clear fails (needed on Windows, where MoveFileEx
        // REPLACE can otherwise replace that file with the source directory).
        std::fs::create_dir_all(images.join("icons")).unwrap();
        std::fs::write(cat.icons_dir("Beta"), b"not-a-dir").unwrap();

        let warn = cat.rename_program("Alpha", "Beta").unwrap();
        assert!(cat.get("Beta").is_some(), "map rename still succeeds");
        assert!(cat.get("Alpha").is_none());
        let warn = warn.expect("expected filesystem warning");
        assert!(
            warn.contains("could not rename program icons dir")
                || warn.contains("could not clear destination icons dir"),
            "unexpected warning: {warn}"
        );
        assert!(icons_old.exists(), "source icons remain when rename fails");
    }

    #[test]
    fn rename_item_reports_fs_warning_when_icon_rename_fails() {
        let (_root, _images, mut cat) = alpha_catalog_with_item("Potion");

        let icons = cat.icons_dir("Alpha");
        std::fs::create_dir_all(&icons).unwrap();
        let src = icons.join("Potion.png");
        std::fs::write(&src, b"icon").unwrap();
        // Destination path exists as a directory so rename(file→dir path) fails.
        std::fs::create_dir_all(icons.join("Elixir.png")).unwrap();

        let warn = cat
            .rename_entity(ProgramEntityKind::Item, "Alpha", "Potion", "Elixir")
            .unwrap();
        assert!(cat.get("Alpha").unwrap().items.contains_key("Elixir"));
        assert!(!cat.get("Alpha").unwrap().items.contains_key("Potion"));
        let warn = warn.expect("expected filesystem warning");
        assert!(
            warn.contains("could not rename item icon"),
            "unexpected warning: {warn}"
        );
        assert!(src.exists());
    }

    #[test]
    fn delete_mask_reports_fs_warning_when_remove_fails() {
        let root = tempfile::tempdir().unwrap();
        let images = root.path().join("images");
        let mut cat = ProgramCatalog::default();
        cat.set_images_root(Some(images.clone()));
        cat.create_program("Alpha").unwrap();
        cat.upsert_entity(
            "Alpha",
            ProgramMask {
                name: "circle".into(),
                ..Default::default()
            },
        )
        .unwrap();

        let masks = cat.masks_dir("Alpha");
        std::fs::create_dir_all(&masks).unwrap();
        let path = masks.join("circle.png");
        std::fs::write(&path, b"mask").unwrap();
        // Force remove_file to fail:
        // - Unix: unlink needs write on the parent directory.
        // - Windows: Rust 1.95+ File::open shares DELETE (and remove_file ignores
        //   readonly), so open exclusively (share_mode 0) to force a sharing violation.
        #[cfg(windows)]
        let _open = {
            use std::os::windows::fs::OpenOptionsExt;
            std::fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(&path)
                .unwrap()
        };
        #[cfg(not(windows))]
        let original_perms = {
            let original = std::fs::metadata(&masks).unwrap().permissions();
            let mut blocked = original.clone();
            blocked.set_readonly(true);
            std::fs::set_permissions(&masks, blocked).unwrap();
            original
        };

        let warn = cat
            .delete_entity(ProgramEntityKind::Mask, "Alpha", "circle")
            .unwrap();
        assert!(!cat.get("Alpha").unwrap().masks.contains_key("circle"));
        let warn = warn.expect("expected filesystem warning");
        assert!(
            warn.contains("could not remove mask image"),
            "unexpected warning: {warn}"
        );
        assert!(path.exists());

        #[cfg(not(windows))]
        std::fs::set_permissions(&masks, original_perms).unwrap();
    }

    #[test]
    fn merge_fs_warning_accumulates() {
        let mut slot = None;
        crate::merge_fs_warning(&mut slot, None);
        assert!(slot.is_none());
        crate::merge_fs_warning(&mut slot, Some("a".into()));
        assert_eq!(slot.as_deref(), Some("a"));
        crate::merge_fs_warning(&mut slot, Some("b".into()));
        assert_eq!(slot.as_deref(), Some("a; b"));
    }

    #[test]
    fn reset_recording_program_wipes_all_resolution_buckets() {
        let mut cat = ProgramCatalog::default();
        cat.set_resolution_key("1920x1080");
        cat.reset_recording_program().unwrap();
        cat.upsert_entity(
            TEMPORARY_PROGRAM,
            ProgramPoint {
                name: "A".into(),
                monitor: 1,
                x: ScalarValue::Int(1),
                y: ScalarValue::Int(2),
            },
        )
        .unwrap();
        cat.set_resolution_key("2560x1440");
        cat.upsert_entity(
            TEMPORARY_PROGRAM,
            ProgramPoint {
                name: "B".into(),
                monitor: 1,
                x: ScalarValue::Int(3),
                y: ScalarValue::Int(4),
            },
        )
        .unwrap();
        cat.reset_recording_program().unwrap();
        let p = cat.get(TEMPORARY_PROGRAM).unwrap();
        assert!(p.points.values().all(|b| b.is_empty()));
    }

    #[test]
    fn no_program_may_be_created_or_renamed_as_the_recording_program() {
        let mut cat = ProgramCatalog::default();
        cat.create_program("Game").unwrap();
        for result in [
            cat.create_program(TEMPORARY_PROGRAM),
            cat.rename_program("Game", TEMPORARY_PROGRAM).map(|_| ()),
        ] {
            assert!(matches!(
                result,
                Err(PersistError::Validate(
                    sqyre_validate::ValidateError::Reserved { .. }
                ))
            ));
        }
        assert!(cat.get("Game").is_some());
    }

    #[test]
    fn process_binding_roundtrip() {
        let yaml = r#"
Demo:
  name: Demo
  processpath: /opt/demo/bin/DemoGame
  windowtitle: Demo Game
  tags: [combat, loot]
  items: {}
  coordinates: {}
  masks: {}
"#;
        let mut cat = catalog_yaml(yaml);
        let p = cat.get("Demo").unwrap();
        assert_eq!(p.process_path, "/opt/demo/bin/DemoGame");
        assert_eq!(p.window_title, "Demo Game");
        assert_eq!(p.tags, vec!["combat".to_string(), "loot".to_string()]);
        cat.set_process_binding("Demo", "/usr/bin/other", "Other")
            .unwrap();
        cat.set_program_tags("Demo", vec!["raid".into()]).unwrap();
        let encoded = cat.to_yaml_value(&Value::Null);
        let cat2 = ProgramCatalog::from_yaml_value(&encoded).unwrap();
        let p2 = cat2.get("Demo").unwrap();
        assert_eq!(p2.process_path, "/usr/bin/other");
        assert_eq!(p2.window_title, "Other");
        assert_eq!(p2.tags, vec!["raid".to_string()]);
        assert_eq!(
            cat2.program_macro_tags("Demo"),
            vec!["Demo".to_string(), "raid".to_string()]
        );
    }

    #[test]
    fn program_name_tag_is_derived_and_follows_rename() {
        let yaml = r#"
Demo:
  name: Demo
  tags: [Demo, loot]
  items: {}
  coordinates: {}
  masks: {}
Raid:
  name: Raid
  tags: [Demo, Demo/night]
  items: {}
  coordinates: {}
  masks: {}
"#;
        let mut cat = catalog_yaml(yaml);
        assert_eq!(cat.get("Demo").unwrap().tags, vec!["loot".to_string()]);
        assert_eq!(
            cat.program_macro_tags("Demo"),
            vec!["Demo".to_string(), "loot".to_string()]
        );
        assert_eq!(
            cat.get("Raid").unwrap().tags,
            vec!["Demo".to_string(), "Demo/night".to_string()]
        );

        cat.rename_program("Demo", "Renamed").unwrap();
        assert_eq!(
            cat.program_macro_tags("Renamed"),
            vec!["Renamed".to_string(), "loot".to_string()]
        );
        assert_eq!(
            cat.get("Raid").unwrap().tags,
            vec!["Renamed".to_string(), "Renamed/night".to_string()]
        );

        let encoded = cat.to_yaml_value(&Value::Null);
        let cat2 = ProgramCatalog::from_yaml_value(&encoded).unwrap();
        assert_eq!(cat2.get("Renamed").unwrap().tags, vec!["loot".to_string()]);
        assert_eq!(
            cat2.program_macro_tags("Renamed"),
            vec!["Renamed".to_string(), "loot".to_string()]
        );
    }

    #[test]
    fn process_icon_file_follows_rename_delete_and_clear() {
        let dir = tempfile::tempdir().unwrap();
        let mut cat = ProgramCatalog::default();
        cat.set_images_root(Some(dir.path().to_path_buf()));
        cat.create_program("Demo").unwrap();
        cat.set_process_binding("Demo", "/usr/bin/demo", "Demo")
            .unwrap();

        let path = cat.process_icon_path("Demo");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"png").unwrap();
        assert!(path.is_file());

        cat.rename_program("Demo", "Renamed").unwrap();
        assert!(!cat.process_icon_path("Demo").exists());
        assert!(cat.process_icon_path("Renamed").is_file());

        cat.set_process_binding("Renamed", "", "").unwrap();
        assert!(!cat.process_icon_path("Renamed").exists());

        std::fs::write(cat.process_icon_path("Renamed"), b"png").unwrap();
        cat.delete_program("Renamed").unwrap();
        assert!(!cat.process_icon_path("Renamed").exists());
    }

    #[test]
    fn database_set_programs_from_catalog_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        crate::paths::with_sqyre_dir_override(dir.path().to_path_buf(), || {
            crate::paths::initialize_directories().unwrap();

            let mut cat = ProgramCatalog::default();
            cat.set_resolution_key("1920x1080");
            cat.create_program("Demo").unwrap();
            cat.upsert_entity(
                "Demo",
                ProgramItem {
                    name: "Gem".into(),
                    mask: String::new(),
                    stack_max: 3,
                    grid_cols: 2,
                    grid_rows: 2,
                    tags: vec!["loot".into()],
                },
            )
            .unwrap();
            cat.upsert_entity(
                "Demo",
                ProgramPoint {
                    name: "A".into(),
                    monitor: 1,
                    x: ScalarValue::Int(5),
                    y: ScalarValue::Int(6),
                },
            )
            .unwrap();
            cat.upsert_entity(
                "Demo",
                ProgramSearchArea {
                    name: "Zone".into(),
                    monitor: 1,
                    left_x: ScalarValue::Int(0),
                    top_y: ScalarValue::Int(0),
                    right_x: ScalarValue::Int(50),
                    bottom_y: ScalarValue::Int(50),
                    rows: 1,
                    cols: 1,
                },
            )
            .unwrap();

            let mut db = crate::Database::default();
            db.set_programs_from_catalog(&cat);
            db.save_default().unwrap();

            let loaded = crate::Database::load_default().unwrap();
            let cat2 = loaded.program_catalog().unwrap();
            assert!(cat2.get("Demo").is_some());
            assert_eq!(cat2.get("Demo").unwrap().items["Gem"].tags, vec!["loot"]);
            assert_eq!(
                cat2.get("Demo").unwrap().points["1920x1080"]["A"].x,
                ScalarValue::Int(5)
            );
        });
    }

    #[test]
    fn continue_generation_after_yaml_reload() {
        let mut cat = ProgramCatalog::default();
        cat.create_program("Demo").unwrap();
        let gen_after_mutate = cat.generation();
        assert!(gen_after_mutate > 0);

        // Simulate DataEditor::persist replacing the catalog from YAML.
        let yaml = cat.to_yaml_value(&Value::Null);
        let mut reloaded = ProgramCatalog::from_yaml_value(&yaml).unwrap();
        assert_eq!(reloaded.generation(), 0);
        reloaded.continue_generation_after_reload(gen_after_mutate);
        assert_eq!(reloaded.generation(), gen_after_mutate.wrapping_add(1));
    }
}
