//! Changes to the library, one [`Op`] each, built only for what a kind
//! allows.
//!
//! A [`Target<K>`] names the entity an op changes by its identity, so it
//! still names it after a rename. A [`Made`] is a value a New creates; an
//! [`Entity`] is a value a form edits in a [`Draft`]: a macro's and a
//! program's own settings, or a whole program entity, variable or action.
//! What an entity holds (a macro's actions and variables, a program's
//! entities, an action's children) is not part of it: those change by their
//! own ops. Each op constructor is bounded by the capability its kind's row
//! in `kinds!` gives, so an op a kind does not allow does not compile. An
//! icon variant's image is create-only: it is a [`Made`], never a [`Draft`].

mod apply;
mod place;

pub(crate) use apply::Preview;
pub use apply::{ChangeReport, CommitError};
pub use place::{InItem, InMacro, InProgram, InTree, OfProgram};

use crate::Library;
use sqyre_domain::{
    kind, Action, Atlas, Creatable, Deletable, Duplicable, EntityId, EntityName, InsertSlot, Item,
    Kind, MacroMeta, Mask, OverlayButton, Point, ProgramMeta, Renamable, SearchArea, TreeNodeRef,
    VariableDecl,
};
use std::fmt;
use std::sync::Arc;

/// The entity an op changes, by its identity. Built by [`Library::target`]
/// from an identity the library holds.
pub struct Target<K: Kind> {
    id: EntityId<K>,
}

impl<K: Kind> Target<K> {
    /// The entity's identity.
    pub fn id(self) -> EntityId<K> {
        self.id
    }
}

impl<K: Kind> Clone for Target<K> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<K: Kind> Copy for Target<K> {}
impl<K: Kind> PartialEq for Target<K> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}
impl<K: Kind> Eq for Target<K> {}
impl<K: Kind> fmt::Debug for Target<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Target({:?})", self.id)
    }
}

/// A kind the library holds entities of.
#[diagnostic::on_unimplemented(message = "the library holds no `{Self}` entities")]
pub trait Held: Kind + sealed::Held {}

/// A value a New creates: its kind, where it goes, and how it is made.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a value a New creates",
    note = "a new value is a macro's or program's settings, a program entity, a variable, an action or a variant image"
)]
pub trait Made: sealed::Made + Clone {
    /// The kind of entity it makes.
    type Kind: Held;
    /// Where a new one goes, and under which name.
    type Place;
    /// The op that makes `value` at `place`.
    fn created(place: Self::Place, value: Self) -> Op;
}

/// A value a form edits and an [`Op::update`] saves: what an entity of its
/// kind is, without what it holds.
#[diagnostic::on_unimplemented(
    message = "`{Self}` is not an entity a form edits",
    note = "an entity's draft is its own fields: `MacroMeta`, `ProgramMeta`, a program entity, a `VariableDecl` or an `Action`"
)]
pub trait Entity: Made + sealed::Entity {
    /// The op that saves `value` to `id`.
    fn updated(id: EntityId<Self::Kind>, value: Self) -> Op;
    /// The entity's value as the library holds it.
    fn read(library: &Library, id: EntityId<Self::Kind>) -> Option<Self>;
}

/// An entity's value, being edited, and the entity it is saved to.
#[derive(Debug, Clone, PartialEq)]
pub struct Draft<E: Entity> {
    target: Target<E::Kind>,
    /// The value being edited.
    pub value: E,
}

impl<E: Entity> Draft<E> {
    /// The entity the draft saves to.
    pub fn target(&self) -> Target<E::Kind> {
        self.target
    }
}

/// The PNG bytes of one icon variant. Create-only: replacing a variant's
/// image is a New under its name with overwrite, so no draft edits it.
#[derive(Debug, Clone, PartialEq)]
pub struct VariantImage {
    png: Arc<[u8]>,
}

impl VariantImage {
    /// The bytes of an encoded PNG.
    pub fn png(bytes: impl Into<Arc<[u8]>>) -> Self {
        Self { png: bytes.into() }
    }

    /// The encoded PNG.
    pub fn bytes(&self) -> &[u8] {
        &self.png
    }

    /// The bytes, shared with a commit's file step.
    pub(crate) fn shared(&self) -> Arc<[u8]> {
        self.png.clone()
    }
}

/// A new item with its Original icon, made in one change. Create-only.
#[derive(Debug, Clone, PartialEq)]
pub struct PicturedItem {
    pub item: Item,
    pub original: VariantImage,
}

impl sealed::Made for PicturedItem {}

impl Made for PicturedItem {
    type Kind = kind::Item;
    type Place = InProgram<kind::Item>;
    fn created(place: Self::Place, value: Self) -> Op {
        Op {
            change: Change::Create(Created::PicturedItem(place, value)),
        }
    }
}

/// The PNG bytes of one mask's image. A mask's shape settings are its
/// draft; its image is a file beside the mask ops, set or removed by
/// [`Op::set_mask_image`].
#[derive(Debug, Clone, PartialEq)]
pub struct MaskImage {
    png: Arc<[u8]>,
}

impl MaskImage {
    /// The bytes of an encoded PNG.
    pub fn png(bytes: impl Into<Arc<[u8]>>) -> Self {
        Self { png: bytes.into() }
    }

    /// The encoded PNG.
    pub fn bytes(&self) -> &[u8] {
        &self.png
    }

    /// The bytes, shared with a commit's file step.
    pub(crate) fn shared(&self) -> Arc<[u8]> {
        self.png.clone()
    }
}

/// The PNG bytes of one program's process icon. A program's binding is
/// its draft; its icon is a file beside the program ops, set or removed
/// by [`Op::set_program_icon`] in the same commit that saves the binding.
#[derive(Debug, Clone, PartialEq)]
pub struct ProgramIconImage {
    png: Arc<[u8]>,
}

impl ProgramIconImage {
    /// The bytes of an encoded PNG.
    pub fn png(bytes: impl Into<Arc<[u8]>>) -> Self {
        Self { png: bytes.into() }
    }

    /// The encoded PNG.
    pub fn bytes(&self) -> &[u8] {
        &self.png
    }

    /// The bytes, shared with a commit's file step.
    pub(crate) fn shared(&self) -> Arc<[u8]> {
        self.png.clone()
    }
}

/// How a rename onto a taken name treats the entity holding that name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Replace {
    /// It and what belongs to it go; references to it name the one taking
    /// over, and references to what belonged to it are kept where the one
    /// taking over has something of that name, cleared where not.
    Overwrite,
    /// It and what belongs to it go, and every reference to them is
    /// cleared, as on delete.
    Clear,
}

/// One change to the library. Built only for what the entity's kind allows;
/// [`Writer::preview`](crate::Writer::preview) applies it.
#[must_use]
#[derive(Debug, Clone, PartialEq)]
pub struct Op {
    pub(crate) change: Change,
}

impl Op {
    /// A new entity, made from `value` at `place`. A named kind takes the
    /// place's name, or "New ‹Kind›" when it is blank, with a counter while
    /// that name is taken or reserved.
    pub fn create<E: Made>(place: E::Place, value: E) -> Op
    where
        E::Kind: Creatable,
    {
        E::created(place, value)
    }

    /// A copy of the entity, beside it: a named one under its name with a
    /// counter, an action just after it.
    pub fn duplicate<K: Duplicable + Held>(target: Target<K>) -> Op {
        <K as sealed::Held>::duplicate(target.id)
    }

    /// The entity renamed `to`; every reference to it, and to what belongs
    /// to it, follows. A name its kind already uses in the same owner is
    /// refused unless `replace` says what becomes of the entity holding it.
    pub fn rename<K: Renamable + Held>(
        target: Target<K>,
        to: EntityName<K>,
        replace: Option<Replace>,
    ) -> Op {
        <K as sealed::Held>::rename(target.id, to.as_str().to_string(), replace)
    }

    /// The entity deleted, with what belongs to it; every reference to them
    /// is cleared.
    pub fn delete<K: Deletable + Held>(target: Target<K>) -> Op {
        <K as sealed::Held>::delete(target.id)
    }

    /// The broken macro `name` deleted: the entry that does not load,
    /// taken out as written, with its overlay button; every reference
    /// to it is cleared. A macro that loads is not this op's business —
    /// preview refuses when no broken entry holds the name.
    pub fn delete_broken_macro(name: EntityName<kind::Macro>) -> Op {
        Op {
            change: Change::DeleteBroken(sqyre_domain::EntityTarget::Macro(name)),
        }
    }

    /// The broken program `name` deleted, its files trashed like a
    /// loaded program's.
    pub fn delete_broken_program(name: EntityName<kind::Program>) -> Op {
        Op {
            change: Change::DeleteBroken(sqyre_domain::EntityTarget::Program(name)),
        }
    }

    /// A whole macro document takes the place of the macro `replaces`
    /// (loaded or broken, by name), or joins the library under `name`
    /// when `replaces` is `None` (an import, uniquified free). The
    /// replaced macro's identity is its name: references follow a
    /// rename, its overlay button follows too, and nothing else is
    /// cleared. One commit, one undo step.
    pub fn replace_macro_document(
        replaces: Option<EntityName<kind::Macro>>,
        name: EntityName<kind::Macro>,
        macro_: sqyre_domain::Macro,
    ) -> Op {
        Op {
            change: Change::ReplaceMacroDocument {
                replaces,
                name,
                macro_,
            },
        }
    }

    /// The draft saved to its entity. What the entity holds is kept.
    pub fn update<E: Entity>(draft: Draft<E>) -> Op {
        E::updated(draft.target.id, draft.value)
    }

    /// Seed the Temporary program if absent (recording's reserved
    /// program; only the door creates it, by this change).
    pub(crate) fn seed_temporary_program() -> Op {
        Op {
            change: Change::SeedTemporaryProgram,
        }
    }

    /// Seed (or repair) the Quick Access Hub button in General. The
    /// one creation that bypasses the named-after-a-macro check, for
    /// the reserved hub name only; ordinary creation still refuses
    /// macro-less names.
    pub(crate) fn seed_quick_access_hub() -> Op {
        Op {
            change: Change::SeedQuickAccessHub,
        }
    }

    /// The mask `target`'s image set from `image`, replacing the one it
    /// had, or removed when `image` is `None`. The mask's shape
    /// settings stay stored either way; searches fall back to them
    /// while no image file is there. One undo step: the replaced or
    /// removed file waits in the trash.
    pub fn set_mask_image(target: Target<kind::Mask>, image: Option<MaskImage>) -> Op {
        Op {
            change: Change::SetMaskImage {
                target: target.id,
                image,
            },
        }
    }

    /// The program `target`'s process icon set from `image`, replacing
    /// the one it had, or removed when `image` is `None`. The program's
    /// binding stays its draft's; this only keeps its icon file in step
    /// with it. One undo step: the replaced or removed file waits in
    /// the trash.
    pub fn set_program_icon(target: Target<kind::Program>, image: Option<ProgramIconImage>) -> Op {
        Op {
            change: Change::SetProgramIcon {
                target: target.id,
                image,
            },
        }
    }

    /// Whether the op adds something of the user's.
    pub fn adds(&self) -> bool {
        matches!(
            self.change,
            Change::Create(_)
                | Change::Duplicate(_)
                | Change::ReplaceMacroDocument { replaces: None, .. }
        )
    }

    /// Whether the op deletes something of the user's.
    pub fn deletes(&self) -> bool {
        matches!(self.change, Change::Delete(_) | Change::DeleteBroken(_))
    }

    /// The actions, all of one macro, moved together into list `to` of
    /// its tree, at `slot` and in the order given.
    pub fn move_actions(targets: &[Target<kind::Action>], to: TreeNodeRef, slot: InsertSlot) -> Op {
        Op {
            change: Change::Move {
                targets: targets.iter().map(|target| target.id).collect(),
                to,
                slot,
            },
        }
    }
}

/// An op's change, its types erased to one per kind.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Change {
    Create(Created),
    Duplicate(AnyTarget),
    Rename {
        target: AnyTarget,
        to: String,
        replace: Option<Replace>,
    },
    Delete(AnyTarget),
    /// A broken macro or program entry deleted by name: it has no
    /// identity to target, only the name its file holds it by.
    DeleteBroken(sqyre_domain::EntityTarget),
    /// The Temporary program is seeded (recording's reserved program:
    /// no user op may create it, so the door seeds it internally).
    SeedTemporaryProgram,
    /// The Quick Access Hub button is seeded into General (or its
    /// locked face repaired): created with General, never by a user op.
    SeedQuickAccessHub,
    /// A mask's image set from `image`, or removed when `None`.
    SetMaskImage {
        target: EntityId<kind::Mask>,
        image: Option<MaskImage>,
    },
    /// A program's process icon set from `image`, or removed when `None`.
    SetProgramIcon {
        target: EntityId<kind::Program>,
        image: Option<ProgramIconImage>,
    },
    /// A whole macro document replaces the macro it names (or joins
    /// the library when `replaces` is `None`).
    ReplaceMacroDocument {
        replaces: Option<EntityName<kind::Macro>>,
        name: EntityName<kind::Macro>,
        macro_: sqyre_domain::Macro,
    },
    Update(Updated),
    Move {
        targets: Vec<EntityId<kind::Action>>,
        to: TreeNodeRef,
        slot: InsertSlot,
    },
}

/// The entity of each kind the library holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AnyTarget {
    Macro(EntityId<kind::Macro>),
    Action(EntityId<kind::Action>),
    Variable(EntityId<kind::Variable>),
    Program(EntityId<kind::Program>),
    Item(EntityId<kind::Item>),
    Point(EntityId<kind::Point>),
    SearchArea(EntityId<kind::SearchArea>),
    Mask(EntityId<kind::Mask>),
    Atlas(EntityId<kind::Atlas>),
    OverlayButton(EntityId<kind::OverlayButton>),
    Variant(EntityId<kind::Variant>),
}

/// A new entity of each kind, and its place.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Created {
    Macro(EntityName<kind::Macro>, MacroMeta),
    Action(InTree, Action),
    Variable(InMacro, VariableDecl),
    Program(EntityName<kind::Program>, ProgramMeta),
    Item(InProgram<kind::Item>, Item),
    Point(InProgram<kind::Point>, Point),
    SearchArea(InProgram<kind::SearchArea>, SearchArea),
    Mask(InProgram<kind::Mask>, Mask),
    Atlas(InProgram<kind::Atlas>, Atlas),
    OverlayButton(InProgram<kind::OverlayButton>, OverlayButton),
    Variant(InItem, VariantImage),
    PicturedItem(InProgram<kind::Item>, PicturedItem),
}

/// A saved draft of each kind, and its entity.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Updated {
    Macro(EntityId<kind::Macro>, MacroMeta),
    Action(EntityId<kind::Action>, Action),
    Variable(EntityId<kind::Variable>, VariableDecl),
    Program(EntityId<kind::Program>, ProgramMeta),
    Item(EntityId<kind::Item>, Item),
    Point(EntityId<kind::Point>, Point),
    SearchArea(EntityId<kind::SearchArea>, SearchArea),
    Mask(EntityId<kind::Mask>, Mask),
    Atlas(EntityId<kind::Atlas>, Atlas),
    OverlayButton(EntityId<kind::OverlayButton>, OverlayButton),
}

impl Library {
    /// A target for the entity with identity `id`, when the library holds
    /// it.
    pub fn target<K: Held>(&self, id: EntityId<K>) -> Option<Target<K>> {
        K::held(self, id).then_some(Target { id })
    }

    /// A draft of the entity `target` names, to edit and save with
    /// [`Op::update`].
    pub fn draft<E: Entity>(&self, target: Target<E::Kind>) -> Option<Draft<E>> {
        E::read(self, target.id).map(|value| Draft { target, value })
    }
}

pub(crate) mod sealed {
    use super::{Op, Replace};
    use crate::Library;
    use sqyre_domain::{EntityId, Kind};

    /// A kind the library holds: the ops on one of its entities, each
    /// erased to the change it makes. The public constructors bound which
    /// kinds may have which.
    pub trait Held: Kind + Sized {
        fn duplicate(id: EntityId<Self>) -> Op;
        fn rename(id: EntityId<Self>, to: String, replace: Option<Replace>) -> Op;
        fn delete(id: EntityId<Self>) -> Op;
        fn held(library: &Library, id: EntityId<Self>) -> bool;
    }

    /// A value a New creates, erased to the change it makes.
    pub trait Made: Sized {}

    /// A value a form edits, erased to the change it makes.
    pub trait Entity: Made {}
}

macro_rules! held {
    ($($Marker:ident),+) => {$(
        impl sealed::Held for kind::$Marker {
            fn duplicate(id: EntityId<Self>) -> Op {
                Op { change: Change::Duplicate(AnyTarget::$Marker(id)) }
            }
            fn rename(id: EntityId<Self>, to: String, replace: Option<Replace>) -> Op {
                Op { change: Change::Rename { target: AnyTarget::$Marker(id), to, replace } }
            }
            fn delete(id: EntityId<Self>) -> Op {
                Op { change: Change::Delete(AnyTarget::$Marker(id)) }
            }
            fn held(library: &Library, id: EntityId<Self>) -> bool {
                library.holds(AnyTarget::$Marker(id))
            }
        }
        impl Held for kind::$Marker {}
    )+};
}

held!(
    Macro,
    Action,
    Variable,
    Program,
    Item,
    Point,
    SearchArea,
    Mask,
    Atlas,
    OverlayButton,
    Variant
);

/// `$Value` is the draft of a `$Marker` entity, new at a `$Place`, read by
/// `$read`.
macro_rules! entity {
    ($($Value:ty => $Marker:ident at $Place:ty, read $read:path;)+) => {$(
        impl Made for $Value {
            type Kind = kind::$Marker;
            type Place = $Place;
            fn created(place: $Place, value: Self) -> Op {
                Op { change: Change::Create(Created::$Marker(place, value)) }
            }
        }
        impl sealed::Made for $Value {}
        impl Entity for $Value {
            fn updated(id: EntityId<kind::$Marker>, value: Self) -> Op {
                Op { change: Change::Update(Updated::$Marker(id, value)) }
            }
            fn read(library: &Library, id: EntityId<kind::$Marker>) -> Option<Self> {
                $read(library, id)
            }
        }
        impl sealed::Entity for $Value {}
    )+};
}

/// `$Value` is a value a New makes that no form edits.
macro_rules! made {
    ($($Value:ty => $Marker:ident at $Place:ty;)+) => {$(
        impl Made for $Value {
            type Kind = kind::$Marker;
            type Place = $Place;
            fn created(place: $Place, value: Self) -> Op {
                Op { change: Change::Create(Created::$Marker(place, value)) }
            }
        }
        impl sealed::Made for $Value {}
    )+};
}

entity! {
    MacroMeta => Macro at EntityName<kind::Macro>, read apply::read_macro;
    Action => Action at InTree, read apply::read_action;
    VariableDecl => Variable at InMacro, read apply::read_variable;
    ProgramMeta => Program at EntityName<kind::Program>, read apply::read_program;
    Item => Item at InProgram<kind::Item>, read apply::read_of_program;
    Point => Point at InProgram<kind::Point>, read apply::read_of_program;
    SearchArea => SearchArea at InProgram<kind::SearchArea>, read apply::read_of_program;
    Mask => Mask at InProgram<kind::Mask>, read apply::read_of_program;
    Atlas => Atlas at InProgram<kind::Atlas>, read apply::read_of_program;
    OverlayButton => OverlayButton at InProgram<kind::OverlayButton>, read apply::read_of_program;
}

made! {
    VariantImage => Variant at InItem;
}
