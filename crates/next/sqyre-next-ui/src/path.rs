//! [`Path`]: where a node lives in the walk, by identity.
//!
//! Segments are entity identities, never names and never tree
//! positions, so a rename or a move changes no path. The walk uses the
//! path as the egui `Id`: widget state lives in egui's memory under
//! it, and the renderer keeps no second store.

use sqyre_next_domain::{kind, EntityId};

/// One step of a [`Path`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Segment {
    /// A page or other fixed place, by its static name.
    Named(&'static str),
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
    /// An item's icon variant, nested under its item's segment.
    Variant(EntityId<kind::Variant>),
    /// A field of the node the path names so far, by its spec key.
    Field(&'static str),
    /// The `n`th entry of a list under the node the path names so far.
    Index(usize),
}

/// The path of one node in the walk: a short identity chain, hashed as
/// the node's egui `Id`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Path {
    segments: Vec<Segment>,
}

impl Path {
    pub fn root() -> Self {
        Self::default()
    }

    pub fn named(name: &'static str) -> Self {
        Self {
            segments: vec![Segment::Named(name)],
        }
    }

    pub fn macro_(id: EntityId<kind::Macro>) -> Self {
        Self {
            segments: vec![Segment::Macro(id)],
        }
    }

    pub fn action(id: EntityId<kind::Action>) -> Self {
        Self {
            segments: vec![Segment::Action(id)],
        }
    }

    pub fn segments(&self) -> &[Segment] {
        &self.segments
    }

    /// This path with one more segment appended.
    pub fn child(&self, segment: Segment) -> Self {
        let mut segments = self.segments.clone();
        segments.push(segment);
        Self { segments }
    }

    /// This path with its last segment dropped: a tree ancestor in
    /// path terms. (Action paths are flat, so ancestry in the tree
    /// comes from the app's cached rows, not from here.)
    pub fn parent(&self) -> Option<Self> {
        self.segments
            .split_last()
            .filter(|(_, rest)| !rest.is_empty() || self.segments.len() > 1)
            .map(|(_, rest)| Self {
                segments: rest.to_vec(),
            })
            .filter(|p| !p.segments.is_empty())
    }

    pub fn is_root(&self) -> bool {
        self.segments.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn child_and_parent_round_trip() {
        let root = Path::named("macros");
        let action = root.child(Segment::Action(EntityId::new()));
        let field = action.child(Segment::Field("blur"));
        assert_eq!(field.parent(), Some(action.clone()));
        assert_eq!(action.parent(), Some(root.clone()));
        assert_eq!(root.parent(), None);
    }

    #[test]
    fn paths_compare_by_identity() {
        let id = EntityId::<kind::Action>::new();
        assert_eq!(Path::action(id), Path::action(id));
        assert_ne!(Path::action(id), Path::action(EntityId::new()));
    }
}
