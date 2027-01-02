//! Where a new entity goes: a macro or program by its name alone, a
//! variable in a macro, an action in a list of a tree, and a program
//! entity in a program (a point or search area at one screen resolution).

use super::Target;
use sqyre_domain::{
    kind, Atlas, Coordinates, Entities, EntityName, InsertSlot, Item, Kind, Mask, MousePath,
    OverlayButton, Point, Program, ProgramEntityKind, Resolution, SearchArea, TreeNodeRef,
};
use std::fmt;

/// A new action's place: list `parent` of a tree, at `slot`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InTree {
    pub parent: TreeNodeRef,
    pub slot: InsertSlot,
}

/// A new variable's place: macro `macro_`, as `name`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InMacro {
    pub macro_: Target<kind::Macro>,
    pub name: EntityName<kind::Variable>,
}

/// A new icon variant's place: item `item`, as `name`. `overwrite` when the
/// name belongs to a variant whose image it replaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InItem {
    pub item: Target<kind::Item>,
    pub name: EntityName<kind::Variant>,
    pub overwrite: bool,
}

/// A new program entity's place: program `program`, at `at` (a screen
/// resolution for a point or search area, nothing for the rest), as `name`.
pub struct InProgram<K: OfProgram> {
    pub program: Target<kind::Program>,
    pub at: K::At,
    pub name: EntityName<K>,
}

impl<K: OfProgram> Clone for InProgram<K> {
    fn clone(&self) -> Self {
        Self {
            program: self.program,
            at: self.at,
            name: self.name.clone(),
        }
    }
}
impl<K: OfProgram> PartialEq for InProgram<K> {
    fn eq(&self, other: &Self) -> bool {
        self.program == other.program && self.at == other.at && self.name == other.name
    }
}
impl<K: OfProgram> fmt::Debug for InProgram<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("InProgram")
            .field("program", &self.program)
            .field("at", &self.at)
            .field("name", &self.name)
            .finish()
    }
}

/// A kind of entity a program holds, in one list, or in one list per
/// screen resolution.
pub trait OfProgram: Kind + sealed::OfProgram {}

pub(crate) mod sealed {
    use super::*;

    pub trait OfProgram: Kind + Sized {
        /// The kind, among a program's.
        const PROGRAM_KIND: ProgramEntityKind;
        /// Where in a program a list of them is: a resolution, or nothing.
        type At: Copy + PartialEq + fmt::Debug;
        /// The value of one.
        type Value: Clone;
        /// Every list of them in `program`, with where it is.
        fn lists(program: &Program) -> Vec<(Self::At, &List<Self>)>;
        /// Every list of them in `program`, to change.
        fn lists_mut(program: &mut Program) -> Vec<(Self::At, &mut List<Self>)>;
        /// The list at `at`, made when there is none yet.
        fn list_at(program: &mut Program, at: Self::At) -> &mut List<Self>;
    }

    /// One list of a program's entities of kind `K`.
    pub type List<K> = Entities<K, <K as OfProgram>::Value>;
}

macro_rules! in_program {
    ($($Marker:ident: $Value:ty = $field:ident;)+) => {$(
        impl sealed::OfProgram for kind::$Marker {
            const PROGRAM_KIND: ProgramEntityKind = ProgramEntityKind::$Marker;
            type At = ();
            type Value = $Value;
            fn lists(program: &Program) -> Vec<((), &Entities<Self, $Value>)> {
                vec![((), &program.$field)]
            }
            fn lists_mut(program: &mut Program) -> Vec<((), &mut Entities<Self, $Value>)> {
                vec![((), &mut program.$field)]
            }
            fn list_at(program: &mut Program, (): ()) -> &mut Entities<Self, $Value> {
                &mut program.$field
            }
        }
        impl OfProgram for kind::$Marker {}
    )+};
}

in_program! {
    Item: Item = items;
    MousePath: MousePath = mouse_paths;
    Mask: Mask = masks;
    Atlas: Atlas = atlases;
    OverlayButton: OverlayButton = overlay_buttons;
}

macro_rules! per_resolution {
    ($($Marker:ident: $Value:ty = $field:ident;)+) => {$(
        impl sealed::OfProgram for kind::$Marker {
            const PROGRAM_KIND: ProgramEntityKind = ProgramEntityKind::$Marker;
            type At = Resolution;
            type Value = $Value;
            fn lists(program: &Program) -> Vec<(Resolution, &Entities<Self, $Value>)> {
                program.coordinates.iter().map(|(r, c)| (*r, &c.$field)).collect()
            }
            fn lists_mut(program: &mut Program) -> Vec<(Resolution, &mut Entities<Self, $Value>)> {
                program.coordinates.iter_mut().map(|(r, c)| (*r, &mut c.$field)).collect()
            }
            fn list_at(program: &mut Program, at: Resolution) -> &mut Entities<Self, $Value> {
                &mut program.coordinates.entry(at).or_insert_with(Coordinates::default).$field
            }
        }
        impl OfProgram for kind::$Marker {}
    )+};
}

per_resolution! {
    Point: Point = points;
    SearchArea: SearchArea = search_areas;
}
