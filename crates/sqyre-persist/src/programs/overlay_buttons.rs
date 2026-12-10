//! Overlay buttons across the catalog: every program's buttons for the
//! overlay runtime, the references they hold to points and search areas,
//! the macros they are named after, and the General program's Quick Access
//! hub.

use super::ProgramCatalog;
use crate::settings::{
    default_quick_access_hub_button, repair_quick_access_hub, OverlayButtonConfig,
};
use sqyre_domain::{
    coordinate_ref_change, CoordinateRef, EntityChange, EntityTarget, ProgramEntityKind, RefEdit,
    GENERAL_PROGRAM, QUICK_ACCESS_HUB_NAME,
};

fn holder(btn: &OverlayButtonConfig) -> String {
    format!("overlay button “{}” in {}", btn.name, btn.program)
}

impl ProgramCatalog {
    /// Every program's overlay buttons, program by program.
    pub fn overlay_buttons(&self) -> impl Iterator<Item = &OverlayButtonConfig> {
        self.programs
            .values()
            .flat_map(|p| p.overlay_buttons.values())
    }

    /// The button with overlay viewport id `id`.
    pub fn overlay_button(&self, id: &str) -> Option<&OverlayButtonConfig> {
        self.overlay_buttons().find(|b| b.id == id)
    }

    /// The button with overlay viewport id `id`, for live edits (relocation,
    /// enable toggles). Bumps the catalog generation.
    pub fn overlay_button_mut(&mut self, id: &str) -> Option<&mut OverlayButtonConfig> {
        self.bump_generation();
        self.programs
            .values_mut()
            .flat_map(|p| p.overlay_buttons.values_mut())
            .find(|b| b.id == id)
    }

    /// The Quick Access hub (in the General program), if seeded.
    pub fn quick_access_hub(&self) -> Option<&OverlayButtonConfig> {
        self.programs
            .get(GENERAL_PROGRAM)?
            .overlay_buttons
            .get(QUICK_ACCESS_HUB_NAME)
    }

    /// Seed the Quick Access hub into the General program, or restore its
    /// locked face. Returns `true` when the catalog changed.
    pub fn ensure_quick_access_hub(&mut self) -> bool {
        let Some(general) = self.programs.get_mut(GENERAL_PROGRAM) else {
            return false;
        };
        let changed = match general.overlay_buttons.get_mut(QUICK_ACCESS_HUB_NAME) {
            Some(hub) => repair_quick_access_hub(hub),
            None => {
                general.overlay_buttons.insert(
                    QUICK_ACCESS_HUB_NAME.to_string(),
                    default_quick_access_hub_button(),
                );
                true
            }
        };
        if changed {
            self.bump_generation();
        }
        changed
    }
}

impl sqyre_domain::RefHolder for ProgramCatalog {
    /// Rename or clear the catalog's references `change` names: atlas
    /// members and item masks in the entity's program, the points and gate
    /// search areas overlay buttons refer to; buttons named after a renamed
    /// or deleted macro follow it.
    fn follow(&mut self, change: &EntityChange) -> Vec<RefEdit> {
        if change.is_noop() {
            return Vec::new();
        }
        let mut edits = self.follow_own_refs(change);
        edits.extend(self.follow_macro(change));
        for btn in self
            .programs
            .values_mut()
            .flat_map(|p| p.overlay_buttons.values_mut())
        {
            for (field, kind, what) in [
                (&mut btn.point, ProgramEntityKind::Point, "point"),
                (
                    &mut btn.visibility_gate.search_area,
                    ProgramEntityKind::SearchArea,
                    "visibility gate search area",
                ),
            ] {
                let cur = CoordinateRef(std::mem::take(field));
                match coordinate_ref_change(&cur, kind, change) {
                    Some(next) => {
                        *field = next.0;
                        edits.push(RefEdit {
                            holder: String::new(),
                            site: what.into(),
                        });
                    }
                    None => *field = cur.0,
                }
            }
            for edit in edits.iter_mut().filter(|e| e.holder.is_empty()) {
                edit.holder = holder(btn);
            }
        }
        if !edits.is_empty() {
            self.bump_generation();
        }
        edits
    }

    fn preview(&self, change: &EntityChange) -> Vec<RefEdit> {
        self.clone().follow(change)
    }
}

impl ProgramCatalog {
    /// Buttons named after the macro `change` renames take its new name, and
    /// go when it is deleted (in every program).
    fn follow_macro(&mut self, change: &EntityChange) -> Vec<RefEdit> {
        let EntityTarget::Macro(name) = change.target() else {
            return Vec::new();
        };
        let mut edits = Vec::new();
        for (program, data) in &mut self.programs {
            let Some(mut btn) = data.overlay_buttons.remove(name) else {
                continue;
            };
            match change {
                EntityChange::Renamed { new_name, .. } => {
                    btn.set_identity(program, new_name);
                    edits.push(RefEdit {
                        holder: holder(&btn),
                        site: format!("renamed from “{name}”"),
                    });
                    data.overlay_buttons.insert(new_name.clone(), btn);
                }
                EntityChange::Deleted(_) => edits.push(RefEdit {
                    holder: holder(&btn),
                    site: "deleted".into(),
                }),
            }
        }
        edits
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqyre_domain::RefHolder;

    fn catalog() -> ProgramCatalog {
        let mut cat = ProgramCatalog::default();
        cat.create_program("Game").unwrap();
        cat.create_program(GENERAL_PROGRAM).unwrap();
        let mut btn = OverlayButtonConfig::new("Farm", "Game");
        btn.point = "Game~Spot".into();
        btn.visibility_gate.search_area = "Game~Box".into();
        cat.upsert_entity("Game", btn).unwrap();
        cat.upsert_entity(GENERAL_PROGRAM, OverlayButtonConfig::new("Farm", ""))
            .unwrap();
        cat
    }

    #[test]
    fn buttons_take_their_program_and_id_from_where_they_are_stored() {
        let cat = catalog();
        let ids: Vec<_> = cat.overlay_buttons().map(|b| b.id.as_str()).collect();
        assert_eq!(ids, ["Game~Farm", "General~Farm"]);
        assert_eq!(
            cat.overlay_button("General~Farm").unwrap().program,
            GENERAL_PROGRAM
        );
    }

    #[test]
    fn deleting_a_point_clears_button_refs_and_reports_them() {
        let mut cat = catalog();
        let edits = cat.follow(&EntityChange::Deleted(EntityTarget::of(
            ProgramEntityKind::Point,
            "Game",
            "Spot",
        )));
        assert_eq!(edits.len(), 1);
        assert_eq!(
            edits[0].to_string(),
            "overlay button “Farm” in Game — point"
        );
        let btn = cat.overlay_button("Game~Farm").unwrap();
        assert!(btn.point.is_empty());
        assert_eq!(btn.visibility_gate.search_area, "Game~Box");
    }

    #[test]
    fn macro_rename_and_delete_follow_to_every_program() {
        let mut cat = catalog();
        let renamed = cat.follow(&EntityChange::Renamed {
            target: EntityTarget::Macro("Farm".into()),
            new_name: "Harvest".into(),
        });
        assert_eq!(renamed.len(), 2);
        assert!(cat.overlay_button("Game~Harvest").is_some());
        assert!(cat.overlay_button("Game~Farm").is_none());
        let deleted = cat.follow(&EntityChange::Deleted(EntityTarget::Macro(
            "Harvest".into(),
        )));
        assert_eq!(deleted.len(), 2);
        assert_eq!(cat.overlay_buttons().count(), 0);
    }

    #[test]
    fn buttons_round_trip_through_program_yaml() {
        let mut data = super::super::ProgramData::default();
        let mut btn = OverlayButtonConfig::new("Farm", "Game");
        btn.icon = "bolt".into();
        btn.size = 64.0;
        btn.border_color = "#ff0000".into();
        btn.bg_alpha = 128;
        btn.point = "Game~Spot".into();
        data.overlay_buttons.insert("Farm".into(), btn.clone());
        let yaml = super::super::encode::encode_program(&data, &Default::default());
        let back = super::super::parse::parse_program("Game", &yaml).unwrap();
        assert_eq!(back.overlay_buttons["Farm"], btn);
    }

    #[test]
    fn omitted_button_style_takes_the_defaults() {
        let yaml: serde_yaml::Value =
            serde_yaml::from_str("overlaybuttons:\n  Farm:\n    x: 1.0\n    y: 2.0\n").unwrap();
        let data = super::super::parse::parse_program("Game", &yaml).unwrap();
        let btn = &data.overlay_buttons["Farm"];
        assert_eq!(btn.id, "Game~Farm");
        assert!(btn.enabled);
        let defaults = OverlayButtonConfig::new("Farm", "Game");
        assert_eq!(
            (btn.size, btn.corner_radius, btn.border_width),
            (defaults.size, defaults.corner_radius, defaults.border_width)
        );
        assert_eq!(
            (btn.border_alpha, btn.icon_alpha, btn.bg_alpha),
            (255, 255, 0)
        );
    }

    #[test]
    fn the_hub_is_seeded_into_general_and_cannot_be_deleted() {
        let mut cat = catalog();
        assert!(cat.ensure_quick_access_hub());
        assert!(!cat.ensure_quick_access_hub());
        let hub = cat.quick_access_hub().unwrap();
        assert!(hub.is_quick_access_hub());
        assert_eq!(hub.id, crate::settings::QUICK_ACCESS_HUB_ID);
        assert!(matches!(
            cat.delete_entity(
                ProgramEntityKind::OverlayButton,
                GENERAL_PROGRAM,
                QUICK_ACCESS_HUB_NAME
            ),
            Err(crate::PersistError::Fixed { .. })
        ));
    }
}
