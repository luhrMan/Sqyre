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
    kind, ActionKind, Entities, EntityKind, EntityName, EntityRef, FieldMut, FieldRef, FieldSpec,
    Follow, Macro, NameKey, NameMut, Program, ProgramEntityKind, TagFilter, TagName, Visit,
};
use std::fmt;

/// One entity: a macro, a program, an entity inside a program, or an icon
/// variant of a program's item, each by its typed name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntityTarget {
    Macro(EntityName<kind::Macro>),
    Program(EntityName<kind::Program>),
    Item(EntityRef<kind::Item>),
    Point(EntityRef<kind::Point>),
    SearchArea(EntityRef<kind::SearchArea>),
    MousePath(EntityRef<kind::MousePath>),
    Mask(EntityRef<kind::Mask>),
    Atlas(EntityRef<kind::Atlas>),
    OverlayButton(EntityRef<kind::OverlayButton>),
    Variant {
        item: EntityRef<kind::Item>,
        name: EntityName<kind::Variant>,
    },
}

/// `$body` with `$name` bound to the target's own name, whatever its kind.
macro_rules! own_name {
    ($target:expr, $name:ident => $body:expr) => {
        match $target {
            EntityTarget::Macro($name) => $body,
            EntityTarget::Program($name) => $body,
            EntityTarget::Variant { name: $name, .. } => $body,
            EntityTarget::Item(EntityRef { name: $name, .. }) => $body,
            EntityTarget::Point(EntityRef { name: $name, .. }) => $body,
            EntityTarget::SearchArea(EntityRef { name: $name, .. }) => $body,
            EntityTarget::MousePath(EntityRef { name: $name, .. }) => $body,
            EntityTarget::Mask(EntityRef { name: $name, .. }) => $body,
            EntityTarget::Atlas(EntityRef { name: $name, .. }) => $body,
            EntityTarget::OverlayButton(EntityRef { name: $name, .. }) => $body,
        }
    };
}

/// `$body` with `$at` bound to the [`EntityRef`] of whichever program
/// entity `$target` is; `$other` for a macro, a program or a variant.
macro_rules! in_program {
    ($target:expr, $at:ident => $body:expr, _ => $other:expr) => {
        match $target {
            EntityTarget::Item($at) => $body,
            EntityTarget::Point($at) => $body,
            EntityTarget::SearchArea($at) => $body,
            EntityTarget::MousePath($at) => $body,
            EntityTarget::Mask($at) => $body,
            EntityTarget::Atlas($at) => $body,
            EntityTarget::OverlayButton($at) => $body,
            EntityTarget::Macro(_) | EntityTarget::Program(_) | EntityTarget::Variant { .. } => {
                $other
            }
        }
    };
}

impl EntityTarget {
    /// The program entity of `kind` named `name` in `program`.
    pub fn of(
        kind: ProgramEntityKind,
        program: impl Into<String>,
        name: impl Into<String>,
    ) -> Self {
        let (program, name) = (program.into(), name.into());
        match kind {
            ProgramEntityKind::Item => Self::Item(EntityRef::new(program, name)),
            ProgramEntityKind::Point => Self::Point(EntityRef::new(program, name)),
            ProgramEntityKind::SearchArea => Self::SearchArea(EntityRef::new(program, name)),
            ProgramEntityKind::MousePath => Self::MousePath(EntityRef::new(program, name)),
            ProgramEntityKind::Mask => Self::Mask(EntityRef::new(program, name)),
            ProgramEntityKind::Atlas => Self::Atlas(EntityRef::new(program, name)),
            ProgramEntityKind::OverlayButton => Self::OverlayButton(EntityRef::new(program, name)),
        }
    }
    /// What kind of entity this target is.
    pub fn kind(&self) -> EntityKind {
        match self {
            Self::Macro(_) => EntityKind::Macro,
            Self::Program(_) => EntityKind::Program,
            Self::Variant { .. } => EntityKind::Variant,
            Self::Item(_) => EntityKind::Of(ProgramEntityKind::Item),
            Self::Point(_) => EntityKind::Of(ProgramEntityKind::Point),
            Self::SearchArea(_) => EntityKind::Of(ProgramEntityKind::SearchArea),
            Self::MousePath(_) => EntityKind::Of(ProgramEntityKind::MousePath),
            Self::Mask(_) => EntityKind::Of(ProgramEntityKind::Mask),
            Self::Atlas(_) => EntityKind::Of(ProgramEntityKind::Atlas),
            Self::OverlayButton(_) => EntityKind::Of(ProgramEntityKind::OverlayButton),
        }
    }
    /// The program a program entity is in; `None` for a macro, a program
    /// or a variant.
    pub fn program(&self) -> Option<&EntityName<kind::Program>> {
        in_program!(self, at => Some(&at.program), _ => None)
    }
    /// The same entity, in the same owner, under the name `name`.
    pub fn renamed(&self, name: &str) -> Self {
        let mut to = self.clone();
        to.name_mut().set(name);
        to
    }
    fn name_mut(&mut self) -> NameMut<'_> {
        own_name!(self, name => name.as_mut())
    }
    /// The entity's own name.
    pub fn name(&self) -> &str {
        own_name!(self, name => name.as_str())
    }
    /// The entity's own name, by key.
    pub fn key(&self) -> &NameKey {
        own_name!(self, name => name.key())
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
    /// `from` is now `to`: the same entity under its new name. Built by
    /// [`EntityChange::renamed`].
    Renamed {
        from: EntityTarget,
        to: EntityTarget,
    },
    Deleted(EntityTarget),
    /// The tag `from` is now `to`, and the tags under it are under `to`. A
    /// tag is no entity: it is only what names it.
    TagRenamed {
        from: TagName,
        to: TagName,
    },
}
impl EntityChange {
    /// `target` renamed to `name`.
    pub fn renamed(target: EntityTarget, name: &str) -> Self {
        let to = target.renamed(name);
        Self::Renamed { from: target, to }
    }
    /// A rename onto the same spelling: nothing to rewrite.
    pub fn is_noop(&self) -> bool {
        match self {
            Self::Renamed { from, to } => from.name() == to.name(),
            Self::TagRenamed { from, to } => from.as_str() == to.as_str(),
            Self::Deleted(_) => false,
        }
    }
    /// The entity changed, under its name before the change; none for a tag.
    pub fn target(&self) -> Option<&EntityTarget> {
        match self {
            Self::Renamed { from: target, .. } | Self::Deleted(target) => Some(target),
            Self::TagRenamed { .. } => None,
        }
    }

    /// What the entity it renames is called now; `None` for a delete and for
    /// a tag.
    pub(crate) fn renamed_to(&self) -> Option<&EntityTarget> {
        match self {
            Self::Renamed { to, .. } => Some(to),
            Self::Deleted(_) | Self::TagRenamed { .. } => None,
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
    /// The change cleared this reference rather than rewriting
    /// it (a delete, or a belonging the taker-over lacks): a
    /// rename-onto prompt marks these (`entities.md`).
    pub cleared: bool,
}

impl fmt::Display for RefEdit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} — {}", self.holder, self.site)
    }
}

/// What an entity name of `kind` whose key is `key` becomes under
/// `change`; `Some("")` clears it. Names compare by key. A program entity's
/// name is scoped by `program`, the key of the program its action names,
/// and is cleared when that program is deleted.
fn name_change(
    kind: EntityKind,
    program: Option<&NameKey>,
    key: &NameKey,
    change: &EntityChange,
) -> Option<String> {
    if key.is_empty() {
        return None;
    }
    let target = change.target()?;
    let in_program = |p: &EntityName<kind::Program>| program == Some(p.key());
    let named = target.kind() == kind
        && target.key() == key
        && match target {
            EntityTarget::Variant { .. } => false,
            EntityTarget::Macro(_) | EntityTarget::Program(_) => true,
            other => other.program().is_some_and(in_program),
        };
    match change {
        EntityChange::Renamed { to, .. } if named => Some(to.name().to_string()),
        EntityChange::Deleted(_) if named => Some(String::new()),
        EntityChange::Deleted(EntityTarget::Program(p))
            if matches!(kind, EntityKind::Of(_)) && in_program(p) =>
        {
            Some(String::new())
        }
        _ => None,
    }
}

/// What a tag becomes under the rename of the tag it is under, or of the
/// program its first segment names, or under that program's delete (`None`
/// drops it); unchanged tags are not returned. Segments compare by key, so
/// "game/Raid" follows "Game".
pub fn tag_change(tag: &TagName, change: &EntityChange) -> Option<Option<TagName>> {
    match change {
        EntityChange::TagRenamed { from, to } => tag.moved(from.key(), to.as_str()).map(Some),
        EntityChange::Renamed {
            from: EntityTarget::Program(program),
            to,
        } => tag
            .moved(&program.key().clone().into(), to.name())
            .map(Some),
        EntityChange::Deleted(EntityTarget::Program(program)) => {
            let of = tag.key().is_under(&program.key().clone().into());
            of.then_some(None)
        }
        EntityChange::Renamed { .. } | EntityChange::Deleted(_) => None,
    }
}

/// Have each of `list` become what `changed` makes of it: unchanged (`None`),
/// dropped (`Some(None)`) or another, each once in the end. One site per entry
/// that changed, called a `noun`, and cleared when it dropped.
fn follow_each<T: PartialEq + std::fmt::Display>(
    list: &mut Vec<T>,
    noun: &str,
    changed: impl Fn(&T) -> Option<Option<T>>,
) -> Vec<(String, bool)> {
    let mut sites = Vec::new();
    let mut next: Vec<T> = Vec::with_capacity(list.len());
    for entry in list.drain(..) {
        let kept = match changed(&entry) {
            Some(edited) => {
                sites.push((format!("{noun} “{entry}”"), edited.is_none()));
                edited
            }
            None => Some(entry),
        };
        next.extend(kept.filter(|kept| !next.contains(kept)));
    }
    *list = next;
    sites
}

/// Have the Image Search tag `filters` follow a rename. A delete leaves them:
/// without its tag a filter would let every item through.
fn follow_tag_filters(filters: &mut Vec<TagFilter>, change: &EntityChange) -> Vec<(String, bool)> {
    follow_each(filters, "tag filter", |filter| {
        let tag = tag_change(filter.tag(), change)??;
        Some(Some(TagFilter::of(filter.is_include(), &tag)))
    })
}

/// Apply `change` to `tags` (deduplicating by key after a rename); one site
/// per tag, cleared when the tag dropped.
pub fn apply_tag_change(tags: &mut Vec<TagName>, change: &EntityChange) -> Vec<(String, bool)> {
    if change.is_noop() {
        return Vec::new();
    }
    follow_each(tags, "tag", |tag| tag_change(tag, change))
}

/// Something that holds references to entities: a macro, the catalog (its
/// own cross-references and overlay buttons), settings. It renames or
/// clears every reference a change names and reports each edit.
pub trait RefHolder {
    fn follow(&mut self, change: &EntityChange) -> Vec<RefEdit>;
    /// What [`Self::follow`] would report, changing nothing.
    fn preview(&self, change: &EntityChange) -> Vec<RefEdit>;
}

/// The live hotkey tag filters: the rename of a tag or of a program renames
/// the tags under it, and a program delete drops them.
pub struct HotkeyTagFilters<'a>(pub &'a mut Vec<TagName>);

impl RefHolder for HotkeyTagFilters<'_> {
    fn follow(&mut self, change: &EntityChange) -> Vec<RefEdit> {
        apply_tag_change(self.0, change)
            .into_iter()
            .map(|(site, cleared)| RefEdit {
                holder: "hotkey tag filters".into(),
                site,
                cleared,
            })
            .collect()
    }

    fn preview(&self, change: &EntityChange) -> Vec<RefEdit> {
        HotkeyTagFilters(&mut self.0.clone()).follow(change)
    }
}

/// Every macro holds references; each edit names the macro it is in.
impl RefHolder for Entities<kind::Macro, Macro> {
    fn follow(&mut self, change: &EntityChange) -> Vec<RefEdit> {
        if change.is_noop() {
            return Vec::new();
        }
        let mut edits = Vec::new();
        self.change_each(|name, macro_| {
            let sites = macro_.follow_refs(change);
            let changed = !sites.is_empty();
            edits.extend(sites.into_iter().map(|(site, cleared)| RefEdit {
                holder: format!("macro “{name}”"),
                site,
                cleared,
            }));
            changed
        });
        edits
    }

    fn preview(&self, change: &EntityChange) -> Vec<RefEdit> {
        self.clone().follow(change)
    }
}

impl Macro {
    /// Rename or clear every reference in this macro that `change` names;
    /// one site per edit (`Mouse Move: Point`, `tag “Game/raid”`).
    pub fn follow_refs(&mut self, change: &EntityChange) -> Vec<(String, bool)> {
        let mut sites = apply_tag_change(&mut self.meta.tags, change);
        self.root.walk_mut(&mut |a| {
            let label = a.action_type().meta().label;
            for (site, cleared) in a.kind.follow_fields(change) {
                sites.push((format!("{label}: {site}"), cleared));
            }
        });
        sites
    }
}

impl ActionKind {
    /// Rename or clear every reference field that names `change`'s target;
    /// one site (the field's label) per edit. A program entity is looked up
    /// in the program the action names. Child actions are the tree walk's.
    fn follow_fields(&mut self, change: &EntityChange) -> Vec<(String, bool)> {
        let mut program = None;
        self.visit(&mut |_, value| {
            if let FieldRef::Ref(p, EntityKind::Program) = value {
                program = Some(NameKey::of(p));
            }
        });
        let program = program.filter(|p| !p.is_empty());
        let mut sites = Vec::new();
        follow_value(self, program.as_ref(), change, "", &mut sites, &mut false);
        sites
    }
}

/// Every program holds references: its tags, item masks, atlas members and
/// overlay buttons. Each edit names the program it is in.
impl RefHolder for Entities<kind::Program, Program> {
    fn follow(&mut self, change: &EntityChange) -> Vec<RefEdit> {
        if change.is_noop() {
            return Vec::new();
        }
        let mut edits = Vec::new();
        self.change_each(|name, program| {
            let mut sites = Vec::new();
            follow_value(
                program,
                Some(name.key()),
                change,
                "",
                &mut sites,
                &mut false,
            );
            let changed = !sites.is_empty();
            edits.extend(sites.into_iter().map(|(site, cleared)| RefEdit {
                holder: format!("program “{name}”"),
                site,
                cleared,
            }));
            changed
        });
        edits
    }

    fn preview(&self, change: &EntityChange) -> Vec<RefEdit> {
        self.clone().follow(change)
    }
}

/// Rename or clear every reference in `value` that `change` names, through
/// its nested values, rows and choices; one site per edit, `at` before the
/// field's label (the keyed row it is in). A program entity named without
/// its program is looked up in `program`. `cleared` is set when a
/// reference is cleared: a row of a list that held one is removed, as an
/// entry naming a deleted entity is; an entity, a keyed row, keeps its
/// emptied field. Actions are left to the tree walk.
fn follow_value(
    value: &mut dyn Visit,
    program: Option<&NameKey>,
    change: &EntityChange,
    at: &str,
    sites: &mut Vec<(String, bool)>,
    cleared: &mut bool,
) {
    value.visit_mut(&mut |spec, field| {
        follow_field(spec, field, program, change, at, sites, cleared)
    });
}

fn follow_field(
    spec: &'static FieldSpec,
    field: FieldMut<'_>,
    program: Option<&NameKey>,
    change: &EntityChange,
    at: &str,
    sites: &mut Vec<(String, bool)>,
    cleared: &mut bool,
) {
    let site = |label: String, cleared: bool| (format!("{at}{label}"), cleared);
    let mut followed = |follow: Follow| {
        if follow != Follow::Untouched {
            *cleared |= follow == Follow::Clear;
            sites.push(site(spec.label.to_string(), follow == Follow::Clear));
        }
    };
    match field {
        FieldMut::Point(r) => followed(r.follow(change)),
        FieldMut::Area(r) => followed(r.follow(change)),
        FieldMut::Path(r) => followed(r.follow(change)),
        FieldMut::Ref(mut name, kind) => {
            if let Some(next) = name_change(kind, program, name.key(), change) {
                let was_cleared = next.is_empty();
                *cleared |= was_cleared;
                name.set(next);
                sites.push(site(spec.label.to_string(), was_cleared));
            }
        }
        FieldMut::ItemRefs(targets) => {
            targets.retain_mut(|target| {
                let was = target.to_wire();
                let follow = target.follow(change);
                if follow != Follow::Untouched {
                    sites.push(site(
                        format!("{} “{was}”", spec.label),
                        follow == Follow::Clear,
                    ));
                }
                follow != Follow::Clear
            });
        }
        FieldMut::Tags(tags) => {
            sites.extend(
                apply_tag_change(tags, change)
                    .into_iter()
                    .map(|(label, cleared)| site(label, cleared)),
            );
        }
        FieldMut::TagFilters(filters) => {
            let followed = follow_tag_filters(filters, change).into_iter();
            sites.extend(followed.map(|(label, cleared)| site(label, cleared)));
        }
        FieldMut::Nested(inner) => follow_value(inner, program, change, at, sites, cleared),
        FieldMut::Toggle(toggled) => {
            if let Some(inner) = toggled.on_mut() {
                follow_value(inner, program, change, at, sites, cleared);
            }
        }
        FieldMut::OneOf(chosen) => {
            let (spec, field) = chosen.chosen_mut();
            follow_field(spec, field, program, change, at, sites, cleared);
        }
        FieldMut::Rows(rows) => {
            let mut gone = Vec::new();
            for i in 0..rows.len() {
                let mut row_cleared = false;
                follow_value(
                    rows.row_mut(i),
                    program,
                    change,
                    at,
                    sites,
                    &mut row_cleared,
                );
                if row_cleared {
                    gone.push(i);
                }
            }
            for i in gone.into_iter().rev() {
                rows.remove(i);
            }
        }
        FieldMut::Keyed(rows) => {
            for i in 0..rows.len() {
                let at = format!("{at}{} “{}”: ", spec.label, rows.key(i));
                follow_value(rows.row_mut(i), program, change, &at, sites, &mut false);
            }
        }
        FieldMut::Text(_)
        | FieldMut::Name(_)
        | FieldMut::Output(..)
        | FieldMut::Bool(_)
        | FieldMut::OptionalBool(_)
        | FieldMut::Number(_)
        | FieldMut::Bounded(..)
        | FieldMut::Positive(_)
        | FieldMut::Monitor(_)
        | FieldMut::OptionalPositive(_)
        | FieldMut::Value(_)
        | FieldMut::NumberExpr(_)
        | FieldMut::Color(_)
        | FieldMut::Count(_)
        | FieldMut::Enum(_)
        | FieldMut::Key(_)
        | FieldMut::OptionalKey(_)
        | FieldMut::Keys(_)
        | FieldMut::FixedColor(_)
        | FieldMut::HexColor(_)
        | FieldMut::Action(_)
        | FieldMut::Actions(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Millis;
    use crate::Move;
    use crate::RunMacro;
    use crate::{root_loop, Action, CoordRef};

    fn move_action(point: &str) -> Action {
        Action::new(ActionKind::Move(Move {
            point: CoordRef::parse(point),
            smooth: false,
            smooth_low: 0.0,
            smooth_high: 0.0,
            smooth_delay_ms: Millis(0),
        }))
    }

    fn image_search(targets: Vec<&str>, area: &str) -> Action {
        Action::new(ActionKind::ImageSearch(Box::new(crate::ImageSearch {
            targets: targets.into_iter().map(crate::ItemRef::parse).collect(),
            tolerance: 0.9,
            detection: crate::DetectionBranch {
                search_area: CoordRef::parse(area),
                ..Default::default()
            },
            ..Default::default()
        })))
    }

    /// `change` followed through `m`, held as the macro "Farm".
    fn follow(m: &mut Macro, change: &EntityChange) -> Vec<RefEdit> {
        let mut macros: Entities<kind::Macro, Macro> =
            [(EntityName::new("Farm"), m.clone())].into_iter().collect();
        let edits = macros.follow(change);
        *m = macros.get(&NameKey::of("Farm")).cloned().unwrap();
        edits
    }

    fn sample() -> Macro {
        let mut m = Macro::new(0, vec![]);
        m.root = root_loop(vec![
            move_action("Game~Spot"),
            image_search(
                vec!["Game~Potion", "Game~Potion~v2", "Other~Potion"],
                "Game~Box",
            ),
        ]);
        m.meta.tags = vec!["Game".into(), "Game/raid".into(), "keep".into()];
        m
    }

    fn collect(m: &Macro) -> (Vec<String>, Vec<String>, String) {
        let (mut points, mut targets, mut area) = (Vec::new(), Vec::new(), String::new());
        m.root.walk(&mut |a| match &a.kind {
            ActionKind::Move(Move { point, .. }) => points.push(point.to_wire()),
            ActionKind::ImageSearch(d) => {
                targets = d.targets.iter().map(crate::ItemRef::to_wire).collect();
                area = d.detection.search_area.to_wire();
            }
            _ => {}
        });
        (points, targets, area)
    }

    fn rename(kind: ProgramEntityKind, old: &str, new: &str) -> EntityChange {
        EntityChange::renamed(EntityTarget::of(kind, "Game", old), new)
    }

    #[test]
    fn programs_and_entities_share_one_kind() {
        let program = EntityTarget::Program(EntityName::new("Game"));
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
            follow(&mut m, &rename(ProgramEntityKind::Point, "Spot", "Spawn")).len(),
            1
        );
        assert_eq!(
            follow(&mut m, &rename(ProgramEntityKind::Item, "Potion", "Elixir")).len(),
            2
        );
        assert_eq!(
            follow(
                &mut m,
                &rename(ProgramEntityKind::SearchArea, "Box", "Area")
            )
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
        let edits = follow(&mut m, &rename(ProgramEntityKind::Point, "Box", "Area"));
        assert!(edits.is_empty());
        assert_eq!(collect(&m).2, "Game~Box");
    }

    #[test]
    fn deleting_an_entity_clears_its_refs_and_reports_each() {
        let mut m = sample();
        let edits = follow(
            &mut m,
            &EntityChange::Deleted(EntityTarget::of(ProgramEntityKind::Item, "Game", "Potion")),
        );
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
        let edits = follow(
            &mut m,
            &EntityChange::renamed(EntityTarget::Program(EntityName::new("Game")), "Quest"),
        );
        assert_eq!(spelled(&m.meta.tags), ["Quest", "Quest/raid", "keep"]);
        let (points, targets, area) = collect(&m);
        assert_eq!(points, ["Quest~Spot"]);
        assert_eq!(targets, ["Quest~Potion", "Quest~Potion~v2", "Other~Potion"]);
        assert_eq!(area, "Quest~Box");
        assert_eq!(edits.len(), 2 + 4);
    }

    #[test]
    fn deleting_a_program_clears_its_refs_and_drops_its_tags() {
        let mut m = sample();
        follow(
            &mut m,
            &EntityChange::Deleted(EntityTarget::Program(EntityName::new("Game"))),
        );
        assert_eq!(spelled(&m.meta.tags), ["keep"]);
        let (points, targets, area) = collect(&m);
        assert_eq!(points, [""]);
        assert_eq!(targets, ["Other~Potion"]);
        assert_eq!(area, "");
    }

    fn navigate(program: &str, atlas: &str) -> Action {
        Action::new(ActionKind::NavigateSelect(Box::new(
            crate::NavigateSelect {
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
                    d.program.to_string(),
                    d.atlas.to_string(),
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

    /// A program and an atlas name follow a rename whatever their case, as
    /// every name compares by key.
    #[test]
    fn navigate_select_follows_its_atlas_spelled_in_another_case() {
        let mut m = Macro::new(0, vec![]);
        m.root = root_loop(vec![navigate("game", "grid")]);
        let edits = follow(&mut m, &rename(ProgramEntityKind::Atlas, "Grid", "Map"));
        assert_eq!(sites(&edits), ["Navigate Select: Atlas"]);
        assert_eq!(navigate_fields(&m).1, "Map");
    }

    #[test]
    fn navigate_atlas_is_scoped_by_its_program() {
        let mut m = Macro::new(0, vec![]);
        m.root = root_loop(vec![navigate("Game", "Grid")]);
        let other = EntityChange::renamed(
            EntityTarget::of(ProgramEntityKind::Atlas, "Other", "Grid"),
            "Map",
        );
        assert!(follow(&mut m, &other).is_empty());
        let edits = follow(&mut m, &rename(ProgramEntityKind::Atlas, "Grid", "Map"));
        assert_eq!(sites(&edits), ["Navigate Select: Atlas"]);
        // In atlas and In collection hold variable names, not entity names.
        assert_eq!(
            navigate_fields(&m),
            ("Game".into(), "Map".into(), "Grid".into(), "Spot".into())
        );
        assert!(follow(&mut m, &rename(ProgramEntityKind::Point, "Spot", "Spawn")).is_empty());
    }

    #[test]
    fn deleting_a_program_clears_navigate_program_and_atlas() {
        let mut m = Macro::new(0, vec![]);
        m.root = root_loop(vec![navigate("Game", "Grid")]);
        let edits = follow(
            &mut m,
            &EntityChange::Deleted(EntityTarget::Program(EntityName::new("Game"))),
        );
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
        let is_ref = |value: FieldRef<'_>| {
            matches!(
                value,
                FieldRef::Ref(..) | FieldRef::ItemRefs(_) | FieldRef::Point(_) | FieldRef::Area(_)
            )
        };
        let mut checked = 0;
        for &ty in crate::ActionType::ALL {
            let mut refs = Vec::new();
            Action::blank(ty).kind.visit(&mut |spec, value| {
                if is_ref(value) {
                    refs.push(spec);
                }
            });
            for field in refs {
                let mut kind = Action::blank(ty).kind;
                let mut target = None;
                kind.visit_mut(&mut |spec, value| match value {
                    FieldMut::Point(r) if spec == field => {
                        *r = CoordRef::point("Game", "X");
                        target = Some(EntityTarget::of(ProgramEntityKind::Point, "Game", "X"));
                    }
                    FieldMut::Area(r) if spec == field => {
                        *r = CoordRef::area("Game", "X");
                        let area = ProgramEntityKind::SearchArea;
                        target = Some(EntityTarget::of(area, "Game", "X"));
                    }
                    FieldMut::Ref(mut p, EntityKind::Program) => {
                        p.set("Game");
                        if spec == field {
                            target = Some(EntityTarget::Program(EntityName::new("Game")));
                        }
                    }
                    FieldMut::Ref(mut m, EntityKind::Macro) if spec == field => {
                        m.set("M");
                        target = Some(EntityTarget::Macro(EntityName::new("M")));
                    }
                    FieldMut::Ref(mut n, EntityKind::Of(k)) if spec == field => {
                        n.set("X");
                        target = Some(EntityTarget::of(k, "Game", "X"));
                    }
                    FieldMut::ItemRefs(targets) if spec == field => {
                        *targets = vec![crate::ItemRef::item("Game", "X")];
                        target = Some(EntityTarget::of(ProgramEntityKind::Item, "Game", "X"));
                    }
                    value if spec == field => {
                        panic!("{ty:?} {}: no test target for {value:?}", spec.key)
                    }
                    _ => {}
                });
                let target = target.unwrap_or_else(|| panic!("{ty:?} {}: not set", field.key));
                let sites = kind.follow_fields(&EntityChange::Deleted(target));
                assert_eq!(sites.len(), 1, "{ty:?} {}: {sites:?}", field.key);
                assert!(sites[0].0.starts_with(field.label), "{ty:?}: {sites:?}");
                assert!(sites[0].1, "{ty:?} {}: a delete clears it", field.key);
                kind.visit(&mut |spec, value| {
                    if spec != field {
                        return;
                    }
                    let empty = match value {
                        FieldRef::Ref(name, _) => name.is_empty(),
                        FieldRef::Point(r) => r.is_unset(),
                        FieldRef::Area(r) => r.is_unset(),
                        FieldRef::ItemRefs(t) => t.is_empty(),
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
            item: EntityRef::new("Game", "Potion"),
            name: EntityName::new(name),
        };
        let edits = follow(&mut m, &EntityChange::renamed(variant("v2"), "v3"));
        assert_eq!(sites(&edits), ["Image Search: Items “Game~Potion~v2”"]);
        assert_eq!(
            collect(&m).1,
            ["Game~Potion", "Game~Potion~v3", "Other~Potion"]
        );
        let edits = follow(&mut m, &EntityChange::Deleted(variant("v3")));
        assert_eq!(sites(&edits), ["Image Search: Items “Game~Potion~v3”"]);
        assert_eq!(collect(&m).1, ["Game~Potion", "Other~Potion"]);
    }

    /// Program "Game": tag "Game/raid", item Bag masked by Round, atlas Grid
    /// of point Close and search area Inv, and the overlay button Farm on
    /// point "Game~Close".
    fn game() -> Entities<kind::Program, Program> {
        let game: Program = serde_yaml::from_str(
            r#"
tags: [Game/raid]
items:
  Bag: { mask: Round }
masks:
  Round: {}
atlases:
  Grid:
    members:
      - point: Close
      - searcharea: Inv
overlaybuttons:
  Farm: { point: Game~Close }
"#,
        )
        .unwrap();
        [
            (EntityName::new("Game"), game),
            (EntityName::new("Other"), Program::default()),
        ]
        .into_iter()
        .collect()
    }

    fn game_of(programs: &Entities<kind::Program, Program>, name: &str) -> Program {
        programs.get(&NameKey::of(name)).unwrap().clone()
    }

    fn members(p: &Program) -> Vec<String> {
        let grid = p.atlases.get(&NameKey::of("grid")).unwrap();
        grid.members.iter().map(|m| m.target.to_string()).collect()
    }

    #[test]
    fn a_program_follows_changes_to_its_own_entities_and_its_name() {
        let mut programs = game();
        let point = |p: &str, n: &str| EntityTarget::of(ProgramEntityKind::Point, p, n);

        assert!(programs
            .follow(&EntityChange::renamed(point("Other", "Close"), "X"))
            .is_empty());

        let edits = programs.follow(&EntityChange::renamed(point("game", "CLOSE"), "Exit"));
        assert_eq!(
            edits.iter().map(ToString::to_string).collect::<Vec<_>>(),
            [
                "program “Game” — Atlases “Grid”: Point",
                "program “Game” — Overlay buttons “Farm”: Point",
            ]
        );
        let p = game_of(&programs, "Game");
        assert_eq!(members(&p), ["point Exit", "search area Inv"]);
        let farm = p.overlay_buttons.get(&NameKey::of("farm")).unwrap();
        assert_eq!(farm.point.to_wire(), "Game~Exit");

        programs.follow(&EntityChange::renamed(
            EntityTarget::of(ProgramEntityKind::Mask, "Game", "round"),
            "Oval",
        ));
        let p = game_of(&programs, "Game");
        assert_eq!(
            p.items.get(&NameKey::of("bag")).unwrap().mask.as_str(),
            "Oval"
        );

        programs.follow(&EntityChange::renamed(
            EntityTarget::Program(EntityName::new("GAME")),
            "Quest",
        ));
        let p = game_of(&programs, "Game");
        assert_eq!(p.meta.tags, [TagName::new("Quest/raid")]);
        let farm = p.overlay_buttons.get(&NameKey::of("farm")).unwrap();
        assert_eq!(farm.point.to_wire(), "Quest~Exit");
    }

    #[test]
    fn a_deleted_atlas_member_leaves_its_atlas_and_a_single_field_is_emptied() {
        let mut programs = game();
        programs.follow(&EntityChange::Deleted(EntityTarget::of(
            ProgramEntityKind::Point,
            "Game",
            "Close",
        )));
        programs.follow(&EntityChange::Deleted(EntityTarget::of(
            ProgramEntityKind::Mask,
            "Game",
            "Round",
        )));
        let p = game_of(&programs, "Game");
        assert_eq!(members(&p), ["search area Inv"]);
        assert!(p
            .overlay_buttons
            .get(&NameKey::of("farm"))
            .unwrap()
            .point
            .is_unset());
        assert!(p.items.get(&NameKey::of("bag")).unwrap().mask.is_empty());
    }

    /// An overlay button's visibility gate is a reference like any
    /// other (entities.md): the item and search area it names follow
    /// their rename, and a delete clears them.
    #[test]
    fn an_overlay_gate_follows_the_item_and_area_it_names() {
        let game: Program = serde_yaml::from_str(
            r#"
items:
  Bag: {}
overlaybuttons:
  Farm:
    point: Game~Close
    showwhenfound: [Game~Bag]
    searcharea: Game~Inv
"#,
        )
        .unwrap();
        let mut programs: Entities<kind::Program, Program> =
            [(EntityName::new("Game"), game)].into_iter().collect();
        let gate = |programs: &Entities<kind::Program, Program>| {
            let farm = game_of(programs, "Game")
                .overlay_buttons
                .get(&NameKey::of("farm"))
                .unwrap()
                .clone();
            farm.show_when_found.expect("the gate")
        };

        programs.follow(&EntityChange::renamed(
            EntityTarget::of(ProgramEntityKind::Item, "game", "bag"),
            "Sack",
        ));
        assert_eq!(
            gate(&programs).targets[0].to_wire(),
            "Game~Sack",
            "the gate's item followed"
        );

        programs.follow(&EntityChange::renamed(
            EntityTarget::of(ProgramEntityKind::SearchArea, "Game", "Inv"),
            "Zone",
        ));
        assert_eq!(
            gate(&programs).search_area.to_wire(),
            "Game~Zone",
            "the gate's search area followed"
        );

        programs.follow(&EntityChange::Deleted(EntityTarget::of(
            ProgramEntityKind::Item,
            "Game",
            "Sack",
        )));
        assert!(
            gate(&programs).targets.is_empty(),
            "deleting the item clears the gate's list entry"
        );
    }

    #[test]
    fn run_macro_follows_its_macro_spelled_in_another_case() {
        let mut m = Macro::new(0, vec![]);
        m.root = root_loop(vec![Action::new(ActionKind::RunMacro(RunMacro {
            macro_name: EntityName::new(" inner"),
        }))]);
        let edits = follow(
            &mut m,
            &EntityChange::renamed(EntityTarget::Macro(EntityName::new("Inner")), "Core"),
        );
        assert_eq!(sites(&edits), ["Run macro: Macro"]);
        let edits = follow(
            &mut m,
            &EntityChange::Deleted(EntityTarget::Macro(EntityName::new("CORE"))),
        );
        assert_eq!(sites(&edits), ["Run macro: Macro"]);
    }

    #[test]
    fn run_macro_follows_its_macro() {
        let mut m = Macro::new(0, vec![]);
        m.root = root_loop(vec![Action::new(ActionKind::RunMacro(RunMacro {
            macro_name: EntityName::new("Inner"),
        }))]);
        let edits = follow(
            &mut m,
            &EntityChange::renamed(EntityTarget::Macro(EntityName::new("Inner")), "Core"),
        );
        assert_eq!(sites(&edits), ["Run macro: Macro"]);
        let edits = follow(
            &mut m,
            &EntityChange::Deleted(EntityTarget::Macro(EntityName::new("Core"))),
        );
        assert_eq!(sites(&edits), ["Run macro: Macro"]);
        m.root.walk(&mut |a| {
            if let ActionKind::RunMacro(RunMacro { macro_name }) = &a.kind {
                assert!(macro_name.is_empty());
            }
        });
    }

    #[test]
    fn a_move_to_cells_follows_its_search_area() {
        let mut m = Macro::new(0, vec![]);
        m.root = root_loop(vec![move_action("Game~Box@1,1-2,2")]);
        assert!(follow(&mut m, &rename(ProgramEntityKind::Point, "Box", "Area")).is_empty());
        let edits = follow(
            &mut m,
            &rename(ProgramEntityKind::SearchArea, "Box", "Area"),
        );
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
        let change = EntityChange::renamed(EntityTarget::Program(EntityName::new("Old")), "New");
        assert_eq!(apply_tag_change(&mut tags, &change).len(), 2);
        assert_eq!(spelled(&tags), ["New", "New/raid", "OldStuff"]);
    }

    fn retag(from: &str, to: &str) -> EntityChange {
        EntityChange::TagRenamed {
            from: from.into(),
            to: to.into(),
        }
    }

    #[test]
    fn a_renamed_tag_takes_those_under_it_along() {
        let mut tags: Vec<TagName> = vec![
            "farm / Wheat".into(),
            "Farm".into(),
            "Farmer".into(),
            "Crops".into(),
            "Old/Farm".into(),
        ];
        assert_eq!(
            apply_tag_change(&mut tags, &retag("Farm", "Crops")).len(),
            2
        );
        assert_eq!(
            spelled(&tags),
            ["Crops/Wheat", "Crops", "Farmer", "Old/Farm"]
        );
        let nested = retag("crops/wheat", "Crops/Rye");
        assert_eq!(apply_tag_change(&mut tags, &nested).len(), 1);
        assert_eq!(spelled(&tags), ["Crops/Rye", "Crops", "Farmer", "Old/Farm"]);
        assert!(apply_tag_change(&mut tags, &retag("Crops", "Crops")).is_empty());
    }

    #[test]
    fn image_search_tags_follow_a_rename_and_outlive_a_delete() {
        let mut action = image_search(vec!["Game~Potion"], "Game~Box");
        if let ActionKind::ImageSearch(search) = &mut action.kind {
            search.target_tags = ["+Game/rare", "-game", "bare", "-Loot"]
                .map(crate::TagFilter::new)
                .into();
            search.tag_priority = vec!["Game/rare".into(), "Loot".into()];
        }
        let mut m = Macro::new(0, vec![]);
        m.root = root_loop(vec![action]);
        let seen = |m: &Macro| {
            let mut seen = Vec::new();
            m.root.walk(&mut |a| {
                if let ActionKind::ImageSearch(search) = &a.kind {
                    seen.extend(search.target_tags.iter().map(ToString::to_string));
                    seen.extend(search.tag_priority.iter().map(ToString::to_string));
                }
            });
            seen
        };
        follow(&mut m, &retag("Loot", "Game"));
        let joined = ["+Game/rare", "-game", "bare", "Game/rare", "Game"];
        assert_eq!(seen(&m), joined, "two filters that became one are one");
        let program = EntityTarget::Program(EntityName::new("Game"));
        let edits = follow(&mut m, &EntityChange::renamed(program, "Quest"));
        let site = "Image Search: tag filter “+Game/rare”";
        assert!(edits.iter().any(|edit| edit.site == site), "{edits:?}");
        let renamed = ["+Quest/rare", "-Quest", "bare", "Quest/rare", "Quest"];
        assert_eq!(seen(&m), renamed);
        let program = EntityTarget::Program(EntityName::new("Quest"));
        follow(&mut m, &EntityChange::Deleted(program));
        assert_eq!(seen(&m), ["+Quest/rare", "-Quest", "bare"]);
    }

    #[test]
    fn program_rename_moves_hotkey_tags_and_nested_paths() {
        let mut tags: Vec<TagName> = vec!["Old".into(), "Old/raid".into(), "keep".into()];
        let rename = |old: &str, new: &str| {
            EntityChange::renamed(EntityTarget::Program(EntityName::new(old)), new)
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
        let change = EntityChange::renamed(EntityTarget::Program(EntityName::new("Game")), "Quest");
        assert_eq!(apply_tag_change(&mut tags, &change).len(), 2);
        assert_eq!(spelled(&tags), ["Quest/Raid", "Quest", "Gamer"]);
        let delete = EntityChange::Deleted(EntityTarget::Program(EntityName::new("QUEST")));
        assert_eq!(apply_tag_change(&mut tags, &delete).len(), 2);
        assert_eq!(spelled(&tags), ["Gamer"]);
    }
}
