//! One interface over every kind of entity the library stores, so a change
//! is applied the same way whatever it names. Each method runs on the
//! library's working copy; files follow after the change is saved, except
//! icon variants, whose file is the variant and is staged.

use super::staged::{variant_names, Staged};
use super::{EntityValue, Library, ProgramFields};
use crate::programs::check_not_fixed;
use crate::{
    OverlayButtonConfig, PersistError, ProgramAtlas, ProgramData, ProgramEntity, ProgramItem,
    ProgramMask, ProgramPoint, ProgramSearchArea, Result,
};
use sqyre_domain::{EntityKind, EntityTarget, Macro, ProgramEntityKind};

/// How the library stores one kind of entity.
pub(crate) trait Entity {
    const KIND: EntityKind;
    /// Whether `target` names a stored entity.
    fn has(lib: &Library, target: &EntityTarget) -> bool;
    /// Store a new entity at `target`: `value`, or a blank one.
    fn create(lib: &mut Library, target: &EntityTarget, value: Option<EntityValue>) -> Result<()>;
    /// Replace the stored fields of `target` with `value`.
    fn update(lib: &mut Library, target: &EntityTarget, value: EntityValue) -> Result<()>;
    fn rename(lib: &mut Library, target: &EntityTarget, new_name: &str) -> Result<()>;
    fn delete(lib: &mut Library, target: &EntityTarget) -> Result<()>;
}

/// Run `$body` with `$T` bound to the [`Entity`] type of `$kind`.
macro_rules! with_entity {
    ($kind:expr, |$T:ident| $body:expr) => {
        match $kind {
            sqyre_domain::EntityKind::Macro => {
                type $T = sqyre_domain::Macro;
                $body
            }
            sqyre_domain::EntityKind::Program => {
                type $T = $crate::ProgramData;
                $body
            }
            sqyre_domain::EntityKind::Variant => {
                type $T = $crate::library::entity::IconVariant;
                $body
            }
            sqyre_domain::EntityKind::Of(kind) => {
                $crate::programs::with_entity_type!(kind, |$T| $body)
            }
        }
    };
}
pub(crate) use with_entity;

fn not_found(target: &EntityTarget) -> PersistError {
    PersistError::EntityNotFound {
        kind: target.kind(),
        name: target.name().to_string(),
    }
}

fn wrong_value(kind: EntityKind) -> PersistError {
    PersistError::ValueKind { kind }
}

/// The program a program entity target is in.
fn program_of(target: &EntityTarget) -> &str {
    match target {
        EntityTarget::Of { program, .. } | EntityTarget::Variant { program, .. } => program,
        EntityTarget::Macro(_) | EntityTarget::Program(_) => "",
    }
}

/// A program entity type's value in an [`EntityValue`].
pub(crate) trait FromValue: Sized {
    fn from_value(value: EntityValue) -> Option<Self>;
}

macro_rules! from_value {
    ($T:ty, $Variant:ident) => {
        impl FromValue for $T {
            fn from_value(value: EntityValue) -> Option<Self> {
                match value {
                    EntityValue::$Variant(v) => Some(*v),
                    _ => None,
                }
            }
        }
    };
}
from_value!(ProgramItem, Item);
from_value!(ProgramPoint, Point);
from_value!(ProgramSearchArea, SearchArea);
from_value!(ProgramMask, Mask);
from_value!(ProgramAtlas, Atlas);
from_value!(OverlayButtonConfig, OverlayButton);

impl<T: ProgramEntity + FromValue> Entity for T {
    const KIND: EntityKind = EntityKind::Of(T::KIND);

    fn has(lib: &Library, target: &EntityTarget) -> bool {
        lib.catalog
            .has_entity(T::KIND, program_of(target), target.name())
    }

    fn create(lib: &mut Library, target: &EntityTarget, value: Option<EntityValue>) -> Result<()> {
        let mut entity = match value {
            Some(v) => T::from_value(v).ok_or(wrong_value(<Self as Entity>::KIND))?,
            None => T::named(target.name().to_string()),
        };
        entity.set_name(target.name().to_string());
        lib.catalog.upsert_entity(program_of(target), entity)
    }

    fn update(lib: &mut Library, target: &EntityTarget, value: EntityValue) -> Result<()> {
        if !Self::has(lib, target) {
            return Err(not_found(target));
        }
        Self::create(lib, target, Some(value))
    }

    fn rename(lib: &mut Library, target: &EntityTarget, new_name: &str) -> Result<()> {
        lib.catalog
            .rename_entity_record(T::KIND, program_of(target), target.name(), new_name)
    }

    fn delete(lib: &mut Library, target: &EntityTarget) -> Result<()> {
        lib.catalog
            .delete_entity_record(T::KIND, program_of(target), target.name())
    }
}

impl Entity for Macro {
    const KIND: EntityKind = EntityKind::Macro;

    fn has(lib: &Library, target: &EntityTarget) -> bool {
        lib.macro_name_taken(target.name(), None)
    }

    fn create(lib: &mut Library, target: &EntityTarget, value: Option<EntityValue>) -> Result<()> {
        let name = target.name();
        sqyre_validate::validate_name(Self::KIND, name)?;
        let mut m = match value {
            Some(EntityValue::Macro(m)) => *m,
            Some(_) => return Err(wrong_value(Self::KIND)),
            None => Macro::new(name, 0, Vec::new()),
        };
        m.name = name.to_string();
        lib.macros.push(m);
        lib.sort_macros();
        Ok(())
    }

    fn update(lib: &mut Library, target: &EntityTarget, value: EntityValue) -> Result<()> {
        let EntityValue::Macro(mut m) = value else {
            return Err(wrong_value(Self::KIND));
        };
        m.name = target.name().to_string();
        if let Some(slot) = lib.macros.iter_mut().find(|x| x.name == target.name()) {
            *slot = *m;
            return Ok(());
        }
        // An entry that did not load is repaired: the macro takes its place.
        lib.broken
            .remove(target.name())
            .ok_or_else(|| not_found(target))?;
        lib.macros.push(*m);
        lib.sort_macros();
        Ok(())
    }

    fn rename(lib: &mut Library, target: &EntityTarget, new_name: &str) -> Result<()> {
        check_not_fixed(Self::KIND, target.name())?;
        sqyre_validate::validate_name(Self::KIND, new_name)?;
        let idx = lib
            .macros
            .iter()
            .position(|m| m.name == target.name())
            .ok_or_else(|| not_found(target))?;
        if lib.macro_name_taken(new_name, Some(idx)) {
            return Err(PersistError::EntityExists {
                kind: Self::KIND,
                name: new_name.to_string(),
            });
        }
        lib.macros[idx].name = new_name.to_string();
        lib.sort_macros();
        Ok(())
    }

    fn delete(lib: &mut Library, target: &EntityTarget) -> Result<()> {
        check_not_fixed(Self::KIND, target.name())?;
        if let Some(idx) = lib.macros.iter().position(|m| m.name == target.name()) {
            lib.macros.remove(idx);
            return Ok(());
        }
        lib.broken
            .remove(target.name())
            .map(drop)
            .ok_or_else(|| not_found(target))
    }
}

impl ProgramFields {
    fn apply(self, catalog: &mut crate::ProgramCatalog, program: &str) -> Result<()> {
        let p = catalog.program_mut(program)?;
        p.process_path = self.process_path;
        p.window_title = self.window_title;
        catalog.set_program_tags(program, self.tags)
    }
}

impl Entity for ProgramData {
    const KIND: EntityKind = EntityKind::Program;

    fn has(lib: &Library, target: &EntityTarget) -> bool {
        lib.catalog.program_name_taken(target.name())
    }

    fn create(lib: &mut Library, target: &EntityTarget, value: Option<EntityValue>) -> Result<()> {
        let fields = match value {
            Some(EntityValue::Program(fields)) => Some(fields),
            Some(_) => return Err(wrong_value(Self::KIND)),
            None => None,
        };
        lib.catalog.create_program(target.name())?;
        match fields {
            Some(fields) => fields.apply(&mut lib.catalog, target.name()),
            None => Ok(()),
        }
    }

    fn update(lib: &mut Library, target: &EntityTarget, value: EntityValue) -> Result<()> {
        let EntityValue::Program(fields) = value else {
            return Err(wrong_value(Self::KIND));
        };
        fields.apply(&mut lib.catalog, target.name())
    }

    fn rename(lib: &mut Library, target: &EntityTarget, new_name: &str) -> Result<()> {
        lib.catalog.rename_program_record(target.name(), new_name)
    }

    fn delete(lib: &mut Library, target: &EntityTarget) -> Result<()> {
        lib.catalog.delete_program_record(target.name())
    }
}

/// The most icon variants one item may have.
const MAX_VARIANTS: usize = 100;

/// An item's icon variant: its image file, staged until the change is saved.
pub(crate) struct IconVariant;

/// The program and item a variant target belongs to.
fn item_of(target: &EntityTarget) -> (&str, &str) {
    match target {
        EntityTarget::Variant { program, item, .. } => (program, item),
        EntityTarget::Macro(_) | EntityTarget::Program(_) | EntityTarget::Of { .. } => ("", ""),
    }
}

fn png_of(value: EntityValue) -> Result<Vec<u8>> {
    match value {
        EntityValue::Variant(png) => Ok(png),
        _ => Err(wrong_value(EntityKind::Variant)),
    }
}

impl Entity for IconVariant {
    const KIND: EntityKind = EntityKind::Variant;

    fn has(lib: &Library, target: &EntityTarget) -> bool {
        let (program, item) = item_of(target);
        variant_names(lib, program, item).contains(target.name())
    }

    fn create(lib: &mut Library, target: &EntityTarget, value: Option<EntityValue>) -> Result<()> {
        let (program, item) = item_of(target);
        let item_kind = EntityKind::Of(ProgramEntityKind::Item);
        if !lib
            .catalog
            .has_entity(ProgramEntityKind::Item, program, item)
        {
            return Err(PersistError::EntityNotFound {
                kind: item_kind,
                name: item.to_string(),
            });
        }
        sqyre_validate::validate_name(Self::KIND, target.name())?;
        if variant_names(lib, program, item).len() >= MAX_VARIANTS {
            return Err(PersistError::TooManyVariants {
                item: item.to_string(),
                max: MAX_VARIANTS,
            });
        }
        let png = png_of(value.ok_or(wrong_value(Self::KIND))?)?;
        lib.staged.push(Staged::Write {
            target: target.clone(),
            png,
        });
        Ok(())
    }

    fn update(lib: &mut Library, target: &EntityTarget, value: EntityValue) -> Result<()> {
        if !Self::has(lib, target) {
            return Err(not_found(target));
        }
        let png = png_of(value)?;
        lib.staged.push(Staged::Write {
            target: target.clone(),
            png,
        });
        Ok(())
    }

    fn rename(lib: &mut Library, target: &EntityTarget, new_name: &str) -> Result<()> {
        check_not_fixed(Self::KIND, target.name())?;
        sqyre_validate::validate_name(Self::KIND, new_name)?;
        if !Self::has(lib, target) {
            return Err(not_found(target));
        }
        let (program, item) = item_of(target);
        let to = EntityTarget::Variant {
            program: program.to_string(),
            item: item.to_string(),
            name: new_name.to_string(),
        };
        if Self::has(lib, &to) {
            return Err(PersistError::EntityExists {
                kind: Self::KIND,
                name: new_name.to_string(),
            });
        }
        lib.staged.push(Staged::Move {
            from: target.clone(),
            to,
        });
        Ok(())
    }

    fn delete(lib: &mut Library, target: &EntityTarget) -> Result<()> {
        check_not_fixed(Self::KIND, target.name())?;
        if !Self::has(lib, target) {
            return Err(not_found(target));
        }
        let (program, item) = item_of(target);
        if variant_names(lib, program, item).len() <= 1 {
            return Err(PersistError::OnlyVariant {
                item: item.to_string(),
            });
        }
        lib.staged.push(Staged::Remove(target.clone()));
        Ok(())
    }
}
