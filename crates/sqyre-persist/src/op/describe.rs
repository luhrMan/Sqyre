//! What an op did, in a few words: "deleted macro Farm". Undo and Redo
//! say it of the step they take.

use super::apply::{locate, locate_variant};
use super::{AnyTarget, Change, Created, OfProgram, Updated};
use crate::Library;
use sqyre_domain::{kind, EntityId, EntityKind, Kind, QUICK_ACCESS_HUB_NAME, TEMPORARY_PROGRAM};

/// `name` after what its kind is called: "macro Farm".
fn named(kind: EntityKind, name: &str) -> String {
    format!("{} {name}", kind.spec().noun)
}

fn named_in<K: OfProgram>(library: &Library, id: EntityId<K>) -> Option<String> {
    locate(library, id).map(|found| named(K::KIND, found.name.as_str()))
}

impl Library {
    /// What `target` is called. An action has no name of its own, so it is
    /// its macro.
    pub(super) fn name_of(&self, target: AnyTarget) -> Option<String> {
        let macro_ = |id| {
            let (name, _) = self.macros.by_id(id)?;
            Some(named(EntityKind::Macro, name.as_str()))
        };
        match target {
            AnyTarget::Macro(id) => macro_(id),
            AnyTarget::Action(id) => macro_(self.action_macro(id)?),
            AnyTarget::Variable(id) => {
                let (_, m) = self.macros.by_id(self.variable_macro(id)?)?;
                let (name, _) = m.variable_decls.by_id(id)?;
                Some(named(EntityKind::Variable, name.as_str()))
            }
            AnyTarget::Program(id) => {
                let (name, _) = self.programs.by_id(id)?;
                Some(named(EntityKind::Program, name.as_str()))
            }
            AnyTarget::Item(id) => named_in(self, id),
            AnyTarget::Point(id) => named_in(self, id),
            AnyTarget::SearchArea(id) => named_in(self, id),
            AnyTarget::MousePath(id) => named_in(self, id),
            AnyTarget::Mask(id) => named_in(self, id),
            AnyTarget::Atlas(id) => named_in(self, id),
            AnyTarget::OverlayButton(id) => named_in(self, id),
            AnyTarget::Variant(id) => locate_variant(self, id)
                .map(|found| named(kind::Variant::KIND, found.name.as_str())),
        }
    }
}

impl Updated {
    fn target(&self) -> AnyTarget {
        match self {
            Self::Macro(id, _) => AnyTarget::Macro(*id),
            Self::Action(id, _) => AnyTarget::Action(*id),
            Self::Variable(id, _) => AnyTarget::Variable(*id),
            Self::Program(id, _) => AnyTarget::Program(*id),
            Self::Item(id, _) => AnyTarget::Item(*id),
            Self::Point(id, _) => AnyTarget::Point(*id),
            Self::SearchArea(id, _) => AnyTarget::SearchArea(*id),
            Self::MousePath(id, _) => AnyTarget::MousePath(*id),
            Self::Mask(id, _) => AnyTarget::Mask(*id),
            Self::Atlas(id, _) => AnyTarget::Atlas(*id),
            Self::OverlayButton(id, _) => AnyTarget::OverlayButton(*id),
        }
    }
}

impl Change {
    /// What the change is made to, as `before` it calls it; `None` for
    /// what the change itself makes.
    pub(super) fn subject(&self, before: &Library) -> Option<String> {
        let target = match self {
            Self::Duplicate(target) | Self::Delete(target) | Self::Rename { target, .. } => *target,
            Self::Update(updated) => updated.target(),
            Self::SetProgramIcon { target, .. } => AnyTarget::Program(*target),
            Self::Move { targets, .. } => AnyTarget::Action(*targets.first()?),
            Self::RenameTag { from, .. } => return Some(format!("tag {from}")),
            Self::DeleteBroken(target) => return Some(named(target.kind(), target.name())),
            Self::SeedTemporaryProgram => {
                return Some(named(EntityKind::Program, TEMPORARY_PROGRAM));
            }
            Self::SeedQuickAccessHub => {
                return Some(named(kind::OverlayButton::KIND, QUICK_ACCESS_HUB_NAME));
            }
            Self::Create(_) | Self::ReplaceMacroDocument { .. } => return None,
        };
        before.name_of(target)
    }

    /// What the change did to `subject`. A change to a macro's actions is
    /// an edit of the macro.
    pub(super) fn describe(&self, subject: &str) -> String {
        let did = match self {
            Self::Rename { to, .. } | Self::RenameTag { name: to, .. } => {
                return format!("renamed {subject} to {to}");
            }
            Self::Create(Created::Action(..))
            | Self::Duplicate(AnyTarget::Action(_))
            | Self::Delete(AnyTarget::Action(_))
            | Self::Move { .. }
            | Self::Update(_)
            | Self::SetProgramIcon { .. }
            | Self::ReplaceMacroDocument {
                replaces: Some(_), ..
            } => "edited",
            Self::Create(Created::Variant(place, _)) if place.overwrite => "edited",
            Self::Create(_)
            | Self::ReplaceMacroDocument { replaces: None, .. }
            | Self::SeedTemporaryProgram
            | Self::SeedQuickAccessHub => "added",
            Self::Duplicate(_) => "duplicated",
            Self::Delete(_) | Self::DeleteBroken(_) => "deleted",
        };
        format!("{did} {subject}")
    }
}
