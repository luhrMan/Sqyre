//! What a rename or delete of a program or program entity does to the
//! references that name it.
//!
//! [`EntityChange`] names the change once; each holder of references
//! ([`Macro`] here, settings and the catalog's own cross-references in
//! sqyre-persist) applies it with one walk that renames or clears every
//! matching reference and reports each one as a [`RefEdit`]. A delete
//! preview runs the same walk on a copy, so what the confirm lists is what
//! the delete does.

use crate::{
    kind, rename_coordinate_entity, rename_coordinate_program, ActionKind, CoordinateRef,
    EntityKind, EntityName, FieldKind, FieldMut, FieldRef, Macro, NameKey, ProgramEntityKind,
    TagName, PROGRAM_DELIMITER,
};
use std::fmt;

/// One entity: a macro, a program, an entity inside a program, or an icon
/// variant of a program's item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntityTarget {
    Macro(EntityName<kind::Macro>),
    Program(String),
    Of {
        kind: ProgramEntityKind,
        program: String,
        name: String,
    },
    Variant {
        program: String,
        item: String,
        name: String,
    },
}

impl EntityTarget {
    pub fn of(
        kind: ProgramEntityKind,
        program: impl Into<String>,
        name: impl Into<String>,
    ) -> Self {
        Self::Of {
            kind,
            program: program.into(),
            name: name.into(),
        }
    }

    /// What kind of entity this target is.
    pub fn kind(&self) -> EntityKind {
        match self {
            Self::Macro(_) => EntityKind::Macro,
            Self::Program(_) => EntityKind::Program,
            Self::Of { kind, .. } => EntityKind::Of(*kind),
            Self::Variant { .. } => EntityKind::Variant,
        }
    }

    /// The same entity, in the same owner, under the name `name`.
    pub fn renamed(&self, name: &str) -> Self {
        let mut to = self.clone();
        match &mut to {
            Self::Macro(n) => *n = EntityName::new(name),
            Self::Program(n) | Self::Of { name: n, .. } | Self::Variant { name: n, .. } => {
                *n = name.to_string();
            }
        }
        to
    }

    /// The entity's own name.
    pub fn name(&self) -> &str {
        match self {
            Self::Macro(name) => name.as_str(),
            Self::Program(name) | Self::Of { name, .. } | Self::Variant { name, .. } => name,
        }
    }
}

impl fmt::Display for EntityTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} “{}”", self.kind().spec().noun, self.name())
    }
}

/// A rename or delete that references must follow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntityChange {
    Renamed {
        target: EntityTarget,
        new_name: String,
    },
    Deleted(EntityTarget),
}

impl EntityChange {
    /// A rename onto the same name: nothing to rewrite.
    pub fn is_noop(&self) -> bool {
        match self {
            Self::Renamed { target, new_name } => target.name() == new_name,
            Self::Deleted(_) => false,
        }
    }

    pub fn target(&self) -> &EntityTarget {
        match self {
            Self::Renamed { target, .. } | Self::Deleted(target) => target,
        }
    }
}

/// One reference a change rewrote or cleared: who holds it and where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefEdit {
    /// e.g. `macro “Farm”`, `overlay button “Farm”`.
    pub holder: String,
    /// e.g. `Mouse Move: Point`, `tag “Game/raid”`.
    pub site: String,
}

impl fmt::Display for RefEdit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} — {}", self.holder, self.site)
    }
}

/// What a coordinate reference becomes under `change`, or `None` when it
/// does not name the target. `kind` is the entity kind the slot holds.
pub fn coordinate_ref_change(
    r: &CoordinateRef,
    kind: ProgramEntityKind,
    change: &EntityChange,
) -> Option<CoordinateRef> {
    if r.is_empty() {
        return None;
    }
    let next = match change {
        EntityChange::Renamed {
            target: EntityTarget::Program(old),
            new_name,
        } => rename_coordinate_program(r, old, new_name),
        EntityChange::Renamed {
            target:
                EntityTarget::Of {
                    kind: k,
                    program,
                    name,
                },
            new_name,
        } if *k == kind => rename_coordinate_entity(r, program, name, new_name),
        EntityChange::Deleted(EntityTarget::Program(program)) => {
            if r.program() != Some(program.as_str()) {
                return None;
            }
            CoordinateRef::default()
        }
        EntityChange::Deleted(EntityTarget::Of {
            kind: k,
            program,
            name,
        }) if *k == kind => {
            if !names_entity(r, program, name) {
                return None;
            }
            CoordinateRef::default()
        }
        _ => return None,
    };
    (next != *r).then_some(next)
}

/// `r` names `program`'s `name` (an unqualified ref matches by name alone,
/// as rename does).
fn names_entity(r: &CoordinateRef, program: &str, name: &str) -> bool {
    r.name() == name && r.program().is_none_or(|p| p == program)
}

/// What a plain entity name of `kind` becomes under `change`; `Some("")`
/// clears it. A program entity's name is scoped by `program`, the program
/// its action names, and is cleared when that program is deleted.
fn name_change(
    kind: EntityKind,
    program: Option<&str>,
    name: &str,
    change: &EntityChange,
) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    let target = change.target();
    let named = target.kind() == kind
        && target.name() == name
        && match target {
            EntityTarget::Of { program: p, .. } => program == Some(p.as_str()),
            EntityTarget::Variant { .. } => false,
            EntityTarget::Macro(_) | EntityTarget::Program(_) => true,
        };
    match change {
        EntityChange::Renamed { new_name, .. } if named => Some(new_name.clone()),
        EntityChange::Deleted(_) if named => Some(String::new()),
        EntityChange::Deleted(EntityTarget::Program(p))
            if matches!(kind, EntityKind::Of(_)) && program == Some(p.as_str()) =>
        {
            Some(String::new())
        }
        _ => None,
    }
}

/// What a Run Macro reference whose key is `key` becomes under `change`:
/// the new name on a rename of that macro, empty on its delete. A reference
/// names the macro whose name has its key.
fn macro_ref_change(key: &NameKey, change: &EntityChange) -> Option<String> {
    let EntityTarget::Macro(target) = change.target() else {
        return None;
    };
    if key.is_empty() || target.key() != key {
        return None;
    }
    match change {
        EntityChange::Renamed { new_name, .. } => Some(new_name.clone()),
        EntityChange::Deleted(_) => Some(String::new()),
    }
}

/// What a qualified name (`program~name[~suffix]`, such as an Image Search
/// item target with its variant) of `kind` becomes under `change`;
/// `Some(None)` drops it. The suffix of an item name is its icon variant,
/// which follows a variant rename or delete.
fn qualified_name_change(
    target: &str,
    kind: ProgramEntityKind,
    change: &EntityChange,
) -> Option<Option<String>> {
    let (prog, rest) = target.split_once(PROGRAM_DELIMITER)?;
    let (item, suffix) = match rest.split_once(PROGRAM_DELIMITER) {
        Some((item, suffix)) => (item, Some(suffix)),
        None => (rest, None),
    };
    let rebuild = |prog: &str, item: &str| match suffix {
        Some(v) => format!("{prog}{PROGRAM_DELIMITER}{item}{PROGRAM_DELIMITER}{v}"),
        None => format!("{prog}{PROGRAM_DELIMITER}{item}"),
    };
    match change {
        EntityChange::Renamed {
            target: EntityTarget::Program(old),
            new_name,
        } if prog == old => Some(Some(rebuild(new_name, item))),
        EntityChange::Renamed {
            target:
                EntityTarget::Of {
                    kind: k,
                    program,
                    name,
                },
            new_name,
        } if *k == kind && prog == program && item == name => Some(Some(rebuild(prog, new_name))),
        EntityChange::Renamed {
            target:
                EntityTarget::Variant {
                    program,
                    item: i,
                    name,
                },
            new_name,
        } if kind == ProgramEntityKind::Item
            && prog == program
            && item == i
            && suffix == Some(name.as_str()) =>
        {
            Some(Some(format!(
                "{prog}{PROGRAM_DELIMITER}{item}{PROGRAM_DELIMITER}{new_name}"
            )))
        }
        EntityChange::Deleted(EntityTarget::Variant {
            program,
            item: i,
            name,
        }) if kind == ProgramEntityKind::Item
            && prog == program
            && item == i
            && suffix == Some(name.as_str()) =>
        {
            Some(None)
        }
        EntityChange::Deleted(EntityTarget::Program(program)) if prog == program => Some(None),
        EntityChange::Deleted(EntityTarget::Of {
            kind: k,
            program,
            name,
        }) if *k == kind && prog == program && item == name => Some(None),
        _ => None,
    }
}

/// What a tag becomes under a program rename (tags whose first segment is
/// the program follow it) or delete (`None` drops it); unchanged tags are
/// not returned. Segments compare by key, so "game/Raid" follows "Game".
pub fn tag_change(tag: &TagName, change: &EntityChange) -> Option<Option<TagName>> {
    let (EntityChange::Renamed {
        target: EntityTarget::Program(program),
        ..
    }
    | EntityChange::Deleted(EntityTarget::Program(program))) = change
    else {
        return None;
    };
    let first = tag.key().segments().first()?;
    if first != &NameKey::of(program) {
        return None;
    }
    match change {
        EntityChange::Renamed { new_name, .. } => {
            let rest: Vec<&str> = tag.segments().skip(1).collect();
            Some(Some(TagName::new(if rest.is_empty() {
                new_name.clone()
            } else {
                format!("{new_name}/{}", rest.join("/"))
            })))
        }
        EntityChange::Deleted(_) => Some(None),
    }
}

/// Apply `change` to `tags` (deduplicating by key after a rename); one site
/// per tag.
pub fn apply_tag_change(tags: &mut Vec<TagName>, change: &EntityChange) -> Vec<String> {
    if change.is_noop() {
        return Vec::new();
    }
    let mut sites = Vec::new();
    let mut next: Vec<TagName> = Vec::with_capacity(tags.len());
    for tag in tags.drain(..) {
        let kept = match tag_change(&tag, change) {
            Some(edited) => {
                sites.push(format!("tag “{tag}”"));
                edited
            }
            None => Some(tag),
        };
        if let Some(kept) = kept {
            if !next.contains(&kept) {
                next.push(kept);
            }
        }
    }
    *tags = next;
    sites
}

/// Something that holds references to entities: a macro, the catalog (its
/// own cross-references and overlay buttons), settings. It renames or
/// clears every reference a change names and reports each edit.
pub trait RefHolder {
    fn follow(&mut self, change: &EntityChange) -> Vec<RefEdit>;
    /// What [`Self::follow`] would report, changing nothing.
    fn preview(&self, change: &EntityChange) -> Vec<RefEdit>;
}

/// The live hotkey tag filters: a program rename renames the tags naming
/// it, and a program delete drops them.
pub struct HotkeyTagFilters<'a>(pub &'a mut Vec<TagName>);

impl RefHolder for HotkeyTagFilters<'_> {
    fn follow(&mut self, change: &EntityChange) -> Vec<RefEdit> {
        apply_tag_change(self.0, change)
            .into_iter()
            .map(|site| RefEdit {
                holder: "hotkey tag filters".into(),
                site,
            })
            .collect()
    }

    fn preview(&self, change: &EntityChange) -> Vec<RefEdit> {
        HotkeyTagFilters(&mut self.0.clone()).follow(change)
    }
}

impl RefHolder for Macro {
    /// Rename or clear every reference in this macro that `change` names.
    fn follow(&mut self, change: &EntityChange) -> Vec<RefEdit> {
        if change.is_noop() {
            return Vec::new();
        }
        let holder = format!("macro “{}”", self.name);
        let mut sites = apply_tag_change(&mut self.tags, change);
        self.root.walk_mut(&mut |a| {
            let label = a.action_type().meta().label;
            for site in a.kind.follow_fields(change) {
                sites.push(format!("{label}: {site}"));
            }
        });
        sites
            .into_iter()
            .map(|site| RefEdit {
                holder: holder.clone(),
                site,
            })
            .collect()
    }

    fn preview(&self, change: &EntityChange) -> Vec<RefEdit> {
        self.clone().follow(change)
    }
}

impl ActionKind {
    /// Rename or clear every reference field that names `change`'s target;
    /// one site (the field's label) per edit.
    fn follow_fields(&mut self, change: &EntityChange) -> Vec<String> {
        let mut program = None;
        self.visit(|spec, value| {
            if let (FieldKind::Ref(EntityKind::Program), FieldRef::Text(p)) = (spec.kind, value) {
                program = Some(p.to_string());
            }
        });
        let program = program.as_deref().filter(|p| !p.is_empty());
        let mut sites = Vec::new();
        self.visit_mut(|spec, value| match (spec.kind, value) {
            (FieldKind::Coord(kind), FieldMut::Coord(r)) => {
                // A ref with a cell selection names a search area.
                let kind = if r.is_collection() {
                    ProgramEntityKind::SearchArea
                } else {
                    kind
                };
                if let Some(next) = coordinate_ref_change(r, kind, change) {
                    *r = next;
                    sites.push(spec.label.to_string());
                }
            }
            (FieldKind::Ref(_), FieldMut::Name(mut name)) => {
                if let Some(next) = macro_ref_change(name.key(), change) {
                    name.set(next);
                    sites.push(spec.label.to_string());
                }
            }
            (FieldKind::Ref(kind), FieldMut::Text(name)) => {
                if let Some(next) = name_change(kind, program, name, change) {
                    *name = next;
                    sites.push(spec.label.to_string());
                }
            }
            (FieldKind::Refs(EntityKind::Of(kind)), FieldMut::Strings(names)) => {
                let mut kept = Vec::with_capacity(names.len());
                for name in names.drain(..) {
                    match qualified_name_change(&name, kind, change) {
                        Some(next) => {
                            sites.push(format!("{} “{name}”", spec.label));
                            kept.extend(next);
                        }
                        None => kept.push(name),
                    }
                }
                *names = kept;
            }
            _ => {}
        });
        sites
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{root_loop, Action};

    fn move_action(point: &str) -> Action {
        Action::new(ActionKind::Move {
            point: CoordinateRef(point.into()),
            smooth: false,
            smooth_low: 0.0,
            smooth_high: 0.0,
            smooth_delay_ms: 0,
        })
    }

    fn image_search(targets: Vec<&str>, area: &str) -> Action {
        Action::new(ActionKind::ImageSearch(Box::new(crate::ImageSearchData {
            targets: targets.into_iter().map(str::to_string).collect(),
            search_area: CoordinateRef(area.into()),
            tolerance: 0.9,
            ..Default::default()
        })))
    }

    fn sample() -> Macro {
        let mut m = Macro::new("Farm", 0, vec![]);
        m.root = root_loop(vec![
            move_action("Game~Spot"),
            image_search(
                vec!["Game~Potion", "Game~Potion~v2", "Other~Potion"],
                "Game~Box",
            ),
        ]);
        m.tags = vec!["Game".into(), "Game/raid".into(), "keep".into()];
        m
    }

    fn collect(m: &Macro) -> (Vec<String>, Vec<String>, String) {
        let (mut points, mut targets, mut area) = (Vec::new(), Vec::new(), String::new());
        m.root.walk(&mut |a| match &a.kind {
            ActionKind::Move { point, .. } => points.push(point.as_str().to_string()),
            ActionKind::ImageSearch(d) => {
                targets.clone_from(&d.targets);
                area = d.search_area.as_str().to_string();
            }
            _ => {}
        });
        (points, targets, area)
    }

    fn rename(kind: ProgramEntityKind, old: &str, new: &str) -> EntityChange {
        EntityChange::Renamed {
            target: EntityTarget::of(kind, "Game", old),
            new_name: new.into(),
        }
    }

    #[test]
    fn programs_and_entities_share_one_kind() {
        let program = EntityTarget::Program("Game".into());
        let point = EntityTarget::of(ProgramEntityKind::Point, "Game", "Spot");
        assert_eq!(program.kind(), EntityKind::Program);
        assert_eq!(point.kind(), EntityKind::Of(ProgramEntityKind::Point));
        assert_eq!(program.to_string(), "program “Game”");
        assert_eq!(point.to_string(), "point “Spot”");
        assert_eq!(EntityKind::Program.spec().title_plural, "Programs");
        assert_eq!(
            EntityKind::from(ProgramEntityKind::SearchArea).spec().title,
            "Search Area"
        );
    }

    #[test]
    fn renames_point_item_and_search_area_refs() {
        let mut m = sample();
        assert_eq!(
            m.follow(&rename(ProgramEntityKind::Point, "Spot", "Spawn"))
                .len(),
            1
        );
        assert_eq!(
            m.follow(&rename(ProgramEntityKind::Item, "Potion", "Elixir"))
                .len(),
            2
        );
        assert_eq!(
            m.follow(&rename(ProgramEntityKind::SearchArea, "Box", "Area"))
                .len(),
            1
        );
        let (points, targets, area) = collect(&m);
        assert_eq!(points, ["Game~Spawn"]);
        assert_eq!(targets, ["Game~Elixir", "Game~Elixir~v2", "Other~Potion"]);
        assert_eq!(area, "Game~Area");
    }

    #[test]
    fn a_kind_only_matches_its_own_refs() {
        let mut m = sample();
        let edits = m.follow(&rename(ProgramEntityKind::Point, "Box", "Area"));
        assert!(edits.is_empty());
        assert_eq!(collect(&m).2, "Game~Box");
    }

    #[test]
    fn deleting_an_entity_clears_its_refs_and_reports_each() {
        let mut m = sample();
        let edits = m.follow(&EntityChange::Deleted(EntityTarget::of(
            ProgramEntityKind::Item,
            "Game",
            "Potion",
        )));
        let sites: Vec<_> = edits.iter().map(|e| e.site.as_str()).collect();
        assert_eq!(
            sites,
            [
                "Image Search: Items “Game~Potion”",
                "Image Search: Items “Game~Potion~v2”"
            ]
        );
        assert_eq!(edits[0].holder, "macro “Farm”");
        assert_eq!(collect(&m).1, ["Other~Potion"]);
    }

    #[test]
    fn renaming_a_program_moves_refs_and_tags() {
        let mut m = sample();
        let edits = m.follow(&EntityChange::Renamed {
            target: EntityTarget::Program("Game".into()),
            new_name: "Quest".into(),
        });
        assert_eq!(spelled(&m.tags), ["Quest", "Quest/raid", "keep"]);
        let (points, targets, area) = collect(&m);
        assert_eq!(points, ["Quest~Spot"]);
        assert_eq!(targets, ["Quest~Potion", "Quest~Potion~v2", "Other~Potion"]);
        assert_eq!(area, "Quest~Box");
        assert_eq!(edits.len(), 2 + 4);
    }

    #[test]
    fn deleting_a_program_clears_its_refs_and_drops_its_tags() {
        let mut m = sample();
        m.follow(&EntityChange::Deleted(EntityTarget::Program("Game".into())));
        assert_eq!(spelled(&m.tags), ["keep"]);
        let (points, targets, area) = collect(&m);
        assert_eq!(points, [""]);
        assert_eq!(targets, ["Other~Potion"]);
        assert_eq!(area, "");
    }

    fn navigate(program: &str, atlas: &str) -> Action {
        Action::new(ActionKind::NavigateSelect(Box::new(
            crate::NavigateSelectData {
                program: program.into(),
                atlas: atlas.into(),
                inputs: crate::NavInputs {
                    atlas: "Grid".into(),
                    collection: "Spot".into(),
                    ..Default::default()
                },
                ..Default::default()
            },
        )))
    }

    fn navigate_fields(m: &Macro) -> (String, String, String, String) {
        let mut out = Default::default();
        m.root.walk(&mut |a| {
            if let ActionKind::NavigateSelect(d) = &a.kind {
                out = (
                    d.program.clone(),
                    d.atlas.clone(),
                    d.inputs.atlas.to_string(),
                    d.inputs.collection.to_string(),
                );
            }
        });
        out
    }

    fn sites(edits: &[RefEdit]) -> Vec<&str> {
        edits.iter().map(|e| e.site.as_str()).collect()
    }

    #[test]
    fn navigate_atlas_is_scoped_by_its_program() {
        let mut m = Macro::new("Nav", 0, vec![]);
        m.root = root_loop(vec![navigate("Game", "Grid")]);
        let other = EntityChange::Renamed {
            target: EntityTarget::of(ProgramEntityKind::Atlas, "Other", "Grid"),
            new_name: "Map".into(),
        };
        assert!(m.follow(&other).is_empty());
        let edits = m.follow(&rename(ProgramEntityKind::Atlas, "Grid", "Map"));
        assert_eq!(sites(&edits), ["Navigate Select: Atlas"]);
        // In atlas and In collection hold variable names, not entity names.
        assert_eq!(
            navigate_fields(&m),
            ("Game".into(), "Map".into(), "Grid".into(), "Spot".into())
        );
        assert!(m
            .follow(&rename(ProgramEntityKind::Point, "Spot", "Spawn"))
            .is_empty());
    }

    #[test]
    fn deleting_a_program_clears_navigate_program_and_atlas() {
        let mut m = Macro::new("Nav", 0, vec![]);
        m.root = root_loop(vec![navigate("Game", "Grid")]);
        let edits = m.follow(&EntityChange::Deleted(EntityTarget::Program("Game".into())));
        assert_eq!(
            sites(&edits),
            ["Navigate Select: Program", "Navigate Select: Atlas"]
        );
        assert_eq!(
            navigate_fields(&m),
            (String::new(), String::new(), "Grid".into(), "Spot".into())
        );
    }

    /// Every reference field in the field table, of every action, is
    /// cleared when its target is deleted, and only that field is
    /// reported. A new reference field is covered once it is in the table.
    #[test]
    fn deleting_a_target_clears_every_reference_field() {
        let is_ref = |kind: FieldKind| {
            matches!(
                kind,
                FieldKind::Ref(_) | FieldKind::Refs(_) | FieldKind::Coord(_)
            )
        };
        let mut checked = 0;
        for &ty in crate::ActionType::ALL {
            let mut refs = Vec::new();
            Action::blank(ty).kind.visit(|spec, _| {
                if is_ref(spec.kind) {
                    refs.push(spec);
                }
            });
            for field in refs {
                let mut kind = Action::blank(ty).kind;
                let mut target = None;
                kind.visit_mut(|spec, value| match (spec.kind, value) {
                    (FieldKind::Coord(k), FieldMut::Coord(r)) if spec == field => {
                        *r = CoordinateRef("Game~X".into());
                        target = Some(EntityTarget::of(k, "Game", "X"));
                    }
                    (FieldKind::Ref(EntityKind::Program), FieldMut::Text(p)) => {
                        *p = "Game".into();
                        if spec == field {
                            target = Some(EntityTarget::Program("Game".into()));
                        }
                    }
                    (FieldKind::Ref(EntityKind::Macro), FieldMut::Name(mut m)) if spec == field => {
                        m.set("M");
                        target = Some(EntityTarget::Macro(EntityName::new("M")));
                    }
                    (FieldKind::Ref(EntityKind::Of(k)), FieldMut::Text(n)) if spec == field => {
                        *n = "X".into();
                        target = Some(EntityTarget::of(k, "Game", "X"));
                    }
                    (FieldKind::Refs(EntityKind::Of(k)), FieldMut::Strings(names))
                        if spec == field =>
                    {
                        *names = vec!["Game~X".into()];
                        target = Some(EntityTarget::of(k, "Game", "X"));
                    }
                    (kind, _) if spec == field => {
                        panic!("{ty:?} {}: no test target for {kind:?}", spec.key)
                    }
                    _ => {}
                });
                let target = target.unwrap_or_else(|| panic!("{ty:?} {}: not set", field.key));
                let sites = kind.follow_fields(&EntityChange::Deleted(target));
                assert_eq!(sites.len(), 1, "{ty:?} {}: {sites:?}", field.key);
                assert!(sites[0].starts_with(field.label), "{ty:?}: {sites:?}");
                kind.visit(|spec, value| {
                    if spec != field {
                        return;
                    }
                    let empty = match value {
                        FieldRef::Text(t) => t.is_empty(),
                        FieldRef::Coord(r) => r.is_empty(),
                        FieldRef::Strings(s) => s.is_empty(),
                        _ => false,
                    };
                    assert!(empty, "{ty:?} {}: still set", spec.key);
                });
                checked += 1;
            }
        }
        assert!(checked > 0, "the table names reference fields");
    }

    #[test]
    fn image_search_targets_follow_their_variant() {
        let mut m = sample();
        let variant = |name: &str| EntityTarget::Variant {
            program: "Game".into(),
            item: "Potion".into(),
            name: name.into(),
        };
        let edits = m.follow(&EntityChange::Renamed {
            target: variant("v2"),
            new_name: "v3".into(),
        });
        assert_eq!(sites(&edits), ["Image Search: Items “Game~Potion~v2”"]);
        assert_eq!(
            collect(&m).1,
            ["Game~Potion", "Game~Potion~v3", "Other~Potion"]
        );
        let edits = m.follow(&EntityChange::Deleted(variant("v3")));
        assert_eq!(sites(&edits), ["Image Search: Items “Game~Potion~v3”"]);
        assert_eq!(collect(&m).1, ["Game~Potion", "Other~Potion"]);
    }

    #[test]
    fn run_macro_follows_its_macro_spelled_in_another_case() {
        let mut m = Macro::new("Outer", 0, vec![]);
        m.root = root_loop(vec![Action::new(ActionKind::RunMacro {
            macro_name: EntityName::new(" inner"),
        })]);
        let edits = m.follow(&EntityChange::Renamed {
            target: EntityTarget::Macro(EntityName::new("Inner")),
            new_name: "Core".into(),
        });
        assert_eq!(sites(&edits), ["Run macro: Macro"]);
        let edits = m.follow(&EntityChange::Deleted(EntityTarget::Macro(
            EntityName::new("CORE"),
        )));
        assert_eq!(sites(&edits), ["Run macro: Macro"]);
    }

    #[test]
    fn run_macro_follows_its_macro() {
        let mut m = Macro::new("Outer", 0, vec![]);
        m.root = root_loop(vec![Action::new(ActionKind::RunMacro {
            macro_name: EntityName::new("Inner"),
        })]);
        let edits = m.follow(&EntityChange::Renamed {
            target: EntityTarget::Macro(EntityName::new("Inner")),
            new_name: "Core".into(),
        });
        assert_eq!(sites(&edits), ["Run macro: Macro"]);
        let edits = m.follow(&EntityChange::Deleted(EntityTarget::Macro(
            EntityName::new("Core"),
        )));
        assert_eq!(sites(&edits), ["Run macro: Macro"]);
        m.root.walk(&mut |a| {
            if let ActionKind::RunMacro { macro_name } = &a.kind {
                assert!(macro_name.is_empty());
            }
        });
    }

    #[test]
    fn a_move_to_cells_follows_its_search_area() {
        let mut m = Macro::new("Cells", 0, vec![]);
        m.root = root_loop(vec![move_action("Game~Box@1,1-2,2")]);
        assert!(m
            .follow(&rename(ProgramEntityKind::Point, "Box", "Area"))
            .is_empty());
        let edits = m.follow(&rename(ProgramEntityKind::SearchArea, "Box", "Area"));
        assert_eq!(sites(&edits), ["Mouse Move: Point"]);
        assert_eq!(collect(&m).0, ["Game~Area@1,1-2,2"]);
    }

    #[test]
    fn renaming_a_program_dedupes_tags() {
        let mut tags = vec![
            "Old".into(),
            "Old/raid".into(),
            "OldStuff".into(),
            "New".into(),
        ];
        let change = EntityChange::Renamed {
            target: EntityTarget::Program("Old".into()),
            new_name: "New".into(),
        };
        assert_eq!(apply_tag_change(&mut tags, &change).len(), 2);
        assert_eq!(spelled(&tags), ["New", "New/raid", "OldStuff"]);
    }

    #[test]
    fn program_rename_moves_hotkey_tags_and_nested_paths() {
        let mut tags: Vec<TagName> = vec!["Old".into(), "Old/raid".into(), "keep".into()];
        let rename = |old: &str, new: &str| EntityChange::Renamed {
            target: EntityTarget::Program(old.into()),
            new_name: new.into(),
        };
        let mut filters = HotkeyTagFilters(&mut tags);
        assert_eq!(filters.preview(&rename("Old", "New")).len(), 2);
        assert_eq!(filters.follow(&rename("Old", "New")).len(), 2);
        assert!(filters.follow(&rename("New", "New")).is_empty());
        assert_eq!(spelled(&tags), ["New", "New/raid", "keep"]);
    }

    fn spelled(tags: &[TagName]) -> Vec<&str> {
        tags.iter().map(TagName::as_str).collect()
    }

    #[test]
    fn a_tag_follows_its_program_spelled_in_another_case() {
        let mut tags: Vec<TagName> = vec![" game / Raid".into(), "GAME".into(), "Gamer".into()];
        let change = EntityChange::Renamed {
            target: EntityTarget::Program("Game".into()),
            new_name: "Quest".into(),
        };
        assert_eq!(apply_tag_change(&mut tags, &change).len(), 2);
        assert_eq!(spelled(&tags), ["Quest/Raid", "Quest", "Gamer"]);
        let delete = EntityChange::Deleted(EntityTarget::Program("QUEST".into()));
        assert_eq!(apply_tag_change(&mut tags, &delete).len(), 2);
        assert_eq!(spelled(&tags), ["Gamer"]);
    }
}
