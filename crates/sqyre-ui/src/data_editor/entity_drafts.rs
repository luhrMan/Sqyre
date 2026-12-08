//! Each catalog entity's form mapping, written once.
//!
//! `load_*` fills the drafts from a saved entity; the matching builder returns
//! what Save stores (`None` while a numeric field does not parse). A form is
//! dirty exactly when Save would change the saved entity.

use super::form_fields::{AtlasMember, FormDrafts};
use super::helpers::parse_i32;
use sqyre_domain::{MaskShape, ScalarValue};
use sqyre_persist::{ProgramAtlas, ProgramItem, ProgramMask, ProgramPoint, ProgramSearchArea};

impl FormDrafts {
    fn entity_name(&self) -> String {
        self.name.trim().to_string()
    }

    pub(crate) fn load_item(&mut self, item: &ProgramItem) {
        self.name = item.name.clone();
        self.cols = item.grid_cols.to_string();
        self.rows = item.grid_rows.to_string();
        self.item.stack_max = item.stack_max.to_string();
        self.item.mask = item.mask.clone();
        self.tags = item.tags.clone();
    }

    pub(crate) fn item(&self) -> Option<ProgramItem> {
        Some(ProgramItem {
            name: self.entity_name(),
            mask: self.item.mask.clone(),
            stack_max: parse_i32(&self.item.stack_max)?,
            grid_cols: parse_i32(&self.cols)?,
            grid_rows: parse_i32(&self.rows)?,
            tags: self.tags.clone(),
        })
    }

    pub(crate) fn load_point(&mut self, pt: &ProgramPoint) {
        self.name = pt.name.clone();
        self.monitor = pt.monitor.max(1);
        self.point.x = pt.x.as_display();
        self.point.y = pt.y.as_display();
    }

    pub(crate) fn point(&self) -> ProgramPoint {
        ProgramPoint {
            name: self.entity_name(),
            monitor: self.monitor.max(1),
            x: ScalarValue::parse_edit(&self.point.x),
            y: ScalarValue::parse_edit(&self.point.y),
        }
    }

    pub(crate) fn load_search_area(&mut self, sa: &ProgramSearchArea) {
        self.name = sa.name.clone();
        self.monitor = sa.monitor.max(1);
        self.rect.load_displays(
            sa.left_x.as_display(),
            sa.top_y.as_display(),
            sa.right_x.as_display(),
            sa.bottom_y.as_display(),
        );
        self.rows = sa.rows.max(1).to_string();
        self.cols = sa.cols.max(1).to_string();
    }

    pub(crate) fn search_area(&self) -> Option<ProgramSearchArea> {
        Some(ProgramSearchArea {
            name: self.entity_name(),
            monitor: self.monitor.max(1),
            left_x: ScalarValue::parse_edit(&self.rect.left),
            top_y: ScalarValue::parse_edit(&self.rect.top),
            right_x: ScalarValue::parse_edit(&self.rect.right),
            bottom_y: ScalarValue::parse_edit(&self.rect.bottom),
            rows: parse_i32(&self.rows)?.max(1),
            cols: parse_i32(&self.cols)?.max(1),
        })
    }

    pub(crate) fn load_mask(&mut self, mask: &ProgramMask) {
        self.name = mask.name.clone();
        self.mask.shape = mask.shape.as_str().to_string();
        self.mask.center_x = mask.center_x.clone();
        self.mask.center_y = mask.center_y.clone();
        self.mask.base = mask.base.clone();
        self.mask.height = mask.height.clone();
        self.mask.radius = mask.radius.clone();
        self.mask.inverse = mask.inverse;
    }

    pub(crate) fn mask(&self) -> Option<ProgramMask> {
        Some(ProgramMask {
            name: self.entity_name(),
            shape: MaskShape::try_parse(&self.mask.shape)?,
            center_x: self.mask.center_x.trim().to_string(),
            center_y: self.mask.center_y.trim().to_string(),
            base: self.mask.base.trim().to_string(),
            height: self.mask.height.trim().to_string(),
            radius: self.mask.radius.trim().to_string(),
            inverse: self.mask.inverse,
        })
    }

    pub(crate) fn load_atlas(&mut self, atlas: &ProgramAtlas) {
        self.name = atlas.name.clone();
        self.atlas.members = atlas
            .members
            .iter()
            .map(|id| AtlasMember {
                enabled: !atlas.disabled.iter().any(|disabled| disabled == id),
                name: id.name.clone(),
                kind: id.kind,
            })
            .collect();
        self.atlas.add.clear();
    }

    pub(crate) fn atlas(&self) -> ProgramAtlas {
        ProgramAtlas {
            name: self.entity_name(),
            members: self.atlas.member_ids(),
            disabled: self.atlas.disabled_ids(),
        }
    }
}

/// A point as Save would store it: monitor slots start at 1.
pub(crate) fn saved_point(pt: &ProgramPoint) -> ProgramPoint {
    ProgramPoint {
        monitor: pt.monitor.max(1),
        ..pt.clone()
    }
}

/// A search area as Save would store it: monitor slot and grid start at 1.
pub(crate) fn saved_search_area(sa: &ProgramSearchArea) -> ProgramSearchArea {
    ProgramSearchArea {
        monitor: sa.monitor.max(1),
        rows: sa.rows.max(1),
        cols: sa.cols.max(1),
        ..sa.clone()
    }
}

/// A mask as Save would store it: expressions trimmed.
pub(crate) fn saved_mask(mask: &ProgramMask) -> ProgramMask {
    let trim = |s: &String| s.trim().to_string();
    ProgramMask {
        center_x: trim(&mask.center_x),
        center_y: trim(&mask.center_y),
        base: trim(&mask.base),
        height: trim(&mask.height),
        radius: trim(&mask.radius),
        ..mask.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loaded_entities_build_back_unchanged() {
        let mut d = FormDrafts::default();
        let item = ProgramItem {
            name: "Potion".into(),
            mask: "m".into(),
            stack_max: 20,
            grid_cols: 2,
            grid_rows: 3,
            tags: vec!["t".into()],
        };
        d.load_item(&item);
        assert_eq!(d.item(), Some(item));

        let sa = ProgramSearchArea {
            name: "hud".into(),
            monitor: 2,
            left_x: ScalarValue::Int(1),
            top_y: ScalarValue::Int(2),
            right_x: ScalarValue::Int(30),
            bottom_y: ScalarValue::Int(40),
            rows: 2,
            cols: 4,
        };
        d.load_search_area(&sa);
        assert_eq!(d.search_area(), Some(sa));

        let mask = ProgramMask {
            name: "ring".into(),
            shape: MaskShape::Circle,
            radius: "5".into(),
            ..ProgramMask::default()
        };
        d.load_mask(&mask);
        assert_eq!(d.mask(), Some(mask));
    }

    #[test]
    fn unparsable_numbers_build_nothing() {
        let d = FormDrafts {
            cols: "x".into(),
            ..FormDrafts::default()
        };
        assert_eq!(d.item(), None);
        assert_eq!(d.search_area(), None);
    }
}
