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
use crate::{images_path, BrokenEntry, PersistError, Result};
use encode::*;
use parse::*;
use serde_yaml::Value;
use sqyre_domain::{EntityKind, ProgramEntityKind};
use std::collections::BTreeMap;
use std::path::PathBuf;
use util::*;

impl ProgramCatalog {
    /// Parse the `programs:` value. A program entry under a key that is not
    /// a string, or whose value is not a mapping (nor empty), is kept as a
    /// [`BrokenEntry`] and written back unchanged. A `programs:` that is not
    /// a mapping fails.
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
            let name = BrokenEntry::name_of(k);
            let error = match (k, v) {
                (Value::String(_), Value::Mapping(_) | Value::Null) => None,
                (Value::String(_), _) => Some("a program must be a mapping of its fields"),
                _ => Some("a program's name must be text"),
            };
            match error {
                None => {
                    out.programs.insert(name.clone(), parse_program(&name, v)?);
                }
                Some(error) => {
                    out.broken.insert(
                        name,
                        BrokenEntry {
                            key: k.clone(),
                            yaml: v.clone(),
                            error: error.to_string(),
                        },
                    );
                }
            }
        }
        Ok(out)
    }

    /// Program entries that did not parse, by name; kept as written.
    pub fn broken(&self) -> &BTreeMap<String, BrokenEntry> {
        &self.broken
    }

    /// Whether a program or a broken program entry holds `name`.
    pub fn program_name_taken(&self, name: &str) -> bool {
        self.programs.contains_key(name) || self.broken.contains_key(name)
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
    pub(crate) fn screen_cap_trash_dir(&self, program: &str) -> PathBuf {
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

    /// Rename an entity through a commit, which follows the rename
    /// through the catalog's own references.
    fn rename_and_follow(
        cat: &mut ProgramCatalog,
        kind: ProgramEntityKind,
        program: &str,
        old: &str,
        new: &str,
    ) {
        cat.apply(&[crate::EntityOp::Rename {
            target: sqyre_domain::EntityTarget::of(kind, program, old),
            new_name: new.into(),
            replace: None,
        }])
        .unwrap();
    }

    /// Delete an entity through a commit, which clears the catalog's
    /// references to it.
    fn delete_and_follow(
        cat: &mut ProgramCatalog,
        kind: ProgramEntityKind,
        program: &str,
        name: &str,
    ) {
        cat.apply(&[crate::EntityOp::Delete {
            target: sqyre_domain::EntityTarget::of(kind, program, name),
        }])
        .unwrap();
    }

    fn catalog_yaml(yaml: &str) -> ProgramCatalog {
        let v: Value = serde_yaml::from_str(yaml).unwrap();
        ProgramCatalog::from_yaml_value(&v).unwrap()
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
        let images = tempfile::tempdir().unwrap();
        cat.set_images_root(Some(images.path().to_path_buf()));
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

    /// Points are monitor-relative: resolving scales by DPI only, whatever
    /// the resolution bucket.
    #[test]
    fn resolve_point_scales_by_dpi_only() {
        let m = Macro::new("t", 0, vec![]);
        for (resolution, scale, want) in [
            ("1920x1080", 1.0, (100, 200)),
            ("1920x1080", 1.5, (150, 300)),
            ("2560x1440", 1.5, (150, 300)),
        ] {
            let mut cat = catalog_yaml(
                r#"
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
"#,
            );
            cat.set_resolution_key(resolution);
            cat.set_runtime_scale(scale);
            let got = cat
                .resolve_point(&CoordinateRef("Game~Spot".into()), &m)
                .unwrap();
            assert_eq!(got, want, "{resolution} @ {scale}");
        }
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
    fn a_saved_catalog_loads_back() {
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

            crate::Library::new(Vec::new(), Default::default(), cat)
                .save_to(crate::db_path())
                .unwrap();

            let loaded = crate::database::Database::load_default().unwrap();
            let cat2 = loaded.program_catalog().unwrap();
            assert!(cat2.get("Demo").is_some());
            assert_eq!(cat2.get("Demo").unwrap().items["Gem"].tags, vec!["loot"]);
            assert_eq!(
                cat2.get("Demo").unwrap().points["1920x1080"]["A"].x,
                ScalarValue::Int(5)
            );
        });
    }

    /// A mask's shape decides which geometry it ignores (I21).
    #[test]
    fn a_mask_ignores_the_geometry_its_shape_does_not_use() {
        let rect = ProgramMask::default();
        let circle = ProgramMask {
            shape: sqyre_domain::MaskShape::Circle,
            ..Default::default()
        };
        for key in ["base", "height", "radius"] {
            assert_eq!(rect.ignores(key), key == "radius", "rectangle {key}");
            assert_eq!(circle.ignores(key), key != "radius", "circle {key}");
        }
        assert!(!rect.ignores("centerx") && !circle.ignores("centerx"));
    }
}
