//! The kinds of named entity Sqyre stores, and the facts about each kind.

use crate::{GENERAL_PROGRAM, ORIGINAL_VARIANT, QUICK_ACCESS_HUB_NAME, TEMPORARY_PROGRAM};

/// How a name of a kind is checked (`sqyre_validate::validate_name`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameRule {
    /// A single safe file-name component without the `~` catalog delimiter:
    /// the name may become a file or folder under the data folder.
    FileName,
    /// Any non-empty name: the entity is named after another (an overlay
    /// button after its macro).
    NamedAfterAnother,
    /// A variable's name: no `$`, `{`, `}` or control characters, and not
    /// one Sqyre sets while a macro runs.
    Variable,
    /// Any name, or none: the entity is known by its place, not its name
    /// (an action), so two may share one.
    Optional,
}

/// A name no user may give an entity of a kind: Sqyre creates the entity
/// that holds it.
#[derive(Debug, PartialEq, Eq)]
pub struct ReservedName {
    pub name: &'static str,
    /// What holds the name, for messages ("the Quick Access hub").
    pub held_by: &'static str,
}

/// Where an entity's files live under the data folder.
#[derive(Debug, PartialEq, Eq)]
pub struct FileLayout {
    /// Folder under the data folder, its parts joined by `/`.
    pub folder: &'static str,
    /// The files sit in a folder per program, `{folder}/{program}/`.
    pub per_program: bool,
    /// What the files' names end in, without the dot.
    pub extension: &'static str,
    /// `{name}~….png` files belong to the entity too (an item's icon
    /// variants).
    pub with_suffixes: bool,
    /// What one file is, for warnings ("item icon").
    pub file_label: &'static str,
    /// What the per-program folder holds, for warnings ("icons").
    pub folder_label: &'static str,
}

impl FileLayout {
    /// PNG images in a folder per program.
    const fn images(
        folder: &'static str,
        folder_label: &'static str,
        file_label: &'static str,
    ) -> Self {
        Self {
            folder,
            per_program: true,
            extension: "png",
            with_suffixes: false,
            file_label,
            folder_label,
        }
    }
}

/// An item's icons: the files of every icon variant, and so the item's too.
const ICONS: FileLayout = FileLayout {
    with_suffixes: true,
    ..FileLayout::images("images/icons", "icons", "item icon")
};

/// What is true of every entity of one kind: how it is named in messages and
/// headings and how it is stored. [`EntityKind::spec`] is the one place these
/// facts are written.
#[derive(Debug, PartialEq, Eq)]
pub struct KindSpec {
    /// Lowercase noun for messages ("search area").
    pub noun: &'static str,
    /// Lowercase plural for messages ("search areas").
    pub plural: &'static str,
    /// Title-case name for labels and headings ("Search Area").
    pub title: &'static str,
    /// Title-case plural for tabs and list headings ("Search Areas").
    pub title_plural: &'static str,
    /// Stored per screen resolution.
    pub per_resolution: bool,
    /// The kind an entity of this kind belongs to; `None` for top-level kinds.
    pub owner: Option<EntityKind>,
    /// How a name is checked.
    pub name_rule: NameRule,
    /// Names only Sqyre gives.
    pub reserved: &'static [ReservedName],
    /// The files that go with an entity, if any.
    pub files: Option<FileLayout>,
    /// Names whose entity can't be renamed or deleted: Sqyre relies on it.
    pub fixed: &'static [&'static str],
}

impl KindSpec {
    const fn named(
        noun: &'static str,
        plural: &'static str,
        title: &'static str,
        title_plural: &'static str,
    ) -> Self {
        Self {
            noun,
            plural,
            title,
            title_plural,
            per_resolution: false,
            owner: None,
            name_rule: NameRule::FileName,
            reserved: &[],
            files: None,
            fixed: &[],
        }
    }

    const fn fixing(self, fixed: &'static [&'static str]) -> Self {
        Self { fixed, ..self }
    }

    const fn with_files(self, files: FileLayout) -> Self {
        Self {
            files: Some(files),
            ..self
        }
    }

    const fn reserving(self, reserved: &'static [ReservedName]) -> Self {
        Self { reserved, ..self }
    }

    const fn named_after_another(self) -> Self {
        self.naming(NameRule::NamedAfterAnother)
    }

    const fn naming(self, name_rule: NameRule) -> Self {
        Self { name_rule, ..self }
    }

    /// The reservation holding `name`, if any; names compare by key.
    pub fn reservation(&self, name: &str) -> Option<&'static ReservedName> {
        let key = crate::NameKey::of(name);
        self.reserved
            .iter()
            .find(|r| crate::NameKey::of(r.name) == key)
    }

    /// Whether `name`'s entity is one Sqyre relies on, so it can't be
    /// renamed or deleted; names compare by key.
    pub fn is_fixed(&self, name: &crate::NameKey) -> bool {
        self.fixed.iter().any(|f| crate::NameKey::of(f) == *name)
    }

    const fn of(self, owner: EntityKind) -> Self {
        Self {
            owner: Some(owner),
            ..self
        }
    }

    const fn per_resolution(self) -> Self {
        Self {
            per_resolution: true,
            ..self
        }
    }
}

const IN_PROGRAM: EntityKind = EntityKind::Program;

/// Overlay buttons are named after their macro, and the hub's button holds
/// this name, so no macro may take it.
const MACRO: KindSpec =
    KindSpec::named("macro", "macros", "Macro", "Macros").reserving(&[ReservedName {
        name: QUICK_ACCESS_HUB_NAME,
        held_by: "the Quick Access hub",
    }]);
/// An action is known by its place in its macro's tree; its name is a label.
const ACTION: KindSpec = KindSpec::named("action", "actions", "Action", "Actions")
    .of(EntityKind::Macro)
    .naming(NameRule::Optional);
const VARIABLE: KindSpec = KindSpec::named("variable", "variables", "Variable", "Variables")
    .of(EntityKind::Macro)
    .naming(NameRule::Variable);
/// A program's own file is the icon of the process it is bound to.
const PROGRAM: KindSpec = KindSpec::named("program", "programs", "Program", "Programs")
    .reserving(&[ReservedName {
        name: TEMPORARY_PROGRAM,
        held_by: "recording",
    }])
    .fixing(&[GENERAL_PROGRAM])
    .with_files(FileLayout {
        per_program: false,
        ..FileLayout::images("images/process", "process icons", "process icon")
    });
const ITEM: KindSpec = KindSpec::named("item", "items", "Item", "Items")
    .of(IN_PROGRAM)
    .with_files(ICONS);
const POINT: KindSpec = KindSpec::named("point", "points", "Point", "Points")
    .of(IN_PROGRAM)
    .per_resolution();
const SEARCH_AREA: KindSpec =
    KindSpec::named("search area", "search areas", "Search Area", "Search Areas")
        .of(IN_PROGRAM)
        .per_resolution()
        .with_files(FileLayout::images(
            "images/SearchAreas",
            "search areas",
            "search area image",
        ));
const MOUSE_PATH: KindSpec =
    KindSpec::named("mouse path", "mouse paths", "Mouse Path", "Mouse Paths")
        .of(IN_PROGRAM)
        .with_files(FileLayout {
            extension: "csv",
            ..FileLayout::images("paths", "mouse paths", "mouse path file")
        });
const MASK: KindSpec = KindSpec::named("mask", "masks", "Mask", "Masks").of(IN_PROGRAM);
const ATLAS: KindSpec = KindSpec::named("atlas", "atlases", "Atlas", "Atlases").of(IN_PROGRAM);
const OVERLAY_BUTTON: KindSpec = KindSpec::named(
    "overlay button",
    "overlay buttons",
    "Overlay Button",
    "Overlay Buttons",
)
.of(IN_PROGRAM)
.named_after_another()
.fixing(&[QUICK_ACCESS_HUB_NAME]);
const VARIANT: KindSpec = KindSpec::named(
    "icon variant",
    "icon variants",
    "Icon Variant",
    "Icon Variants",
)
.of(EntityKind::Of(ProgramEntityKind::Item))
.fixing(&[ORIGINAL_VARIANT])
.with_files(ICONS);

/// Kind of named entity a program stores.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProgramEntityKind {
    Item,
    Point,
    SearchArea,
    /// A recorded movement of the mouse.
    MousePath,
    Mask,
    Atlas,
    /// An always-on-top button that starts the macro it is named after.
    OverlayButton,
}

impl ProgramEntityKind {
    /// Every kind, in the order listings walk them.
    pub const ALL: [Self; 7] = [
        Self::Item,
        Self::Point,
        Self::SearchArea,
        Self::MousePath,
        Self::Mask,
        Self::Atlas,
        Self::OverlayButton,
    ];

    /// The facts about this kind.
    pub const fn spec(self) -> &'static KindSpec {
        match self {
            Self::Item => &ITEM,
            Self::Point => &POINT,
            Self::SearchArea => &SEARCH_AREA,
            Self::MousePath => &MOUSE_PATH,
            Self::Mask => &MASK,
            Self::Atlas => &ATLAS,
            Self::OverlayButton => &OVERLAY_BUTTON,
        }
    }
}

impl std::fmt::Display for ProgramEntityKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.spec().noun)
    }
}

/// Anything Sqyre stores: a macro, one of its actions or variables, a
/// program, one of a program's entities, or an item's icon variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EntityKind {
    Macro,
    /// One action of a macro's tree.
    Action,
    /// One variable a macro declares.
    Variable,
    Program,
    Of(ProgramEntityKind),
    /// One image of an item; the item's files are its variants.
    Variant,
}

impl EntityKind {
    /// Every kind, in the order the Example Map's Kinds table lists them.
    pub const ALL: [Self; 12] = [
        Self::Macro,
        Self::Action,
        Self::Variable,
        Self::Program,
        Self::Of(ProgramEntityKind::Item),
        Self::Of(ProgramEntityKind::Point),
        Self::Of(ProgramEntityKind::SearchArea),
        Self::Of(ProgramEntityKind::MousePath),
        Self::Of(ProgramEntityKind::Mask),
        Self::Of(ProgramEntityKind::Atlas),
        Self::Of(ProgramEntityKind::OverlayButton),
        Self::Variant,
    ];

    /// Whether a program, an item or an icon variant shows as its icon
    /// alone, with the name in the tooltip (`lists.md`).
    pub const fn icon_only(self) -> bool {
        matches!(
            self,
            Self::Program | Self::Of(ProgramEntityKind::Item) | Self::Variant
        )
    }

    /// The facts about this kind.
    pub const fn spec(self) -> &'static KindSpec {
        match self {
            Self::Macro => &MACRO,
            Self::Action => &ACTION,
            Self::Variable => &VARIABLE,
            Self::Program => &PROGRAM,
            Self::Of(kind) => kind.spec(),
            Self::Variant => &VARIANT,
        }
    }

    /// The image files that go with an entity of this kind, if any: a
    /// variant's are the item's, one image per variant.
    pub const fn files(self) -> Option<&'static FileLayout> {
        match self {
            // An item's files are its variants', so both rows name one
            // layout and a change to it changes both.
            Self::Of(ProgramEntityKind::Item) | Self::Variant => Some(&ICONS),
            _ => match &self.spec().files {
                Some(files) => Some(files),
                None => None,
            },
        }
    }
}

impl From<ProgramEntityKind> for EntityKind {
    fn from(kind: ProgramEntityKind) -> Self {
        Self::Of(kind)
    }
}

impl std::fmt::Display for EntityKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.spec().noun)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_lists_every_program_entity_kind_once() {
        for kind in ProgramEntityKind::ALL {
            let n = EntityKind::ALL
                .iter()
                .filter(|k| **k == EntityKind::Of(kind))
                .count();
            assert_eq!(n, 1, "{kind}");
        }
    }

    #[test]
    fn programs_items_and_variants_show_as_their_icons() {
        for kind in EntityKind::ALL {
            let icon_only = matches!(
                kind,
                EntityKind::Program | EntityKind::Of(ProgramEntityKind::Item) | EntityKind::Variant
            );
            assert_eq!(kind.icon_only(), icon_only, "{kind}");
        }
    }
}
