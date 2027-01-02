//! [`Path`]: where a node lives in the walk, by identity.
//!
//! Segments are entity identities, never names and never tree
//! positions, so a rename or a move changes no path. The walk uses the
//! path as the egui `Id`: widget state lives in egui's memory under
//! it, and the renderer keeps no second store.

use sqyre_domain::{kind, EntityId};

/// One step of a [`Path`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Segment {
    /// A page or other fixed place, by its static name.
    Named(&'static str),
    Macro(EntityId<kind::Macro>),
    Action(EntityId<kind::Action>),
    /// The Else of the action the path names so far.
    Else,
    Variable(EntityId<kind::Variable>),
    Program(EntityId<kind::Program>),
    Item(EntityId<kind::Item>),
    Point(EntityId<kind::Point>),
    SearchArea(EntityId<kind::SearchArea>),
    MousePath(EntityId<kind::MousePath>),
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

/// For each segment kind named, the id of the outermost one a path goes
/// through.
macro_rules! outermost_ids {
    ($($name:ident: $Kind:ident,)*) => {$(
        #[doc = concat!("The outermost [`Segment::", stringify!($Kind), "`] this path goes through.")]
        pub fn $name(&self) -> Option<EntityId<kind::$Kind>> {
            self.segments.iter().find_map(|segment| match segment {
                Segment::$Kind(id) => Some(*id),
                _ => None,
            })
        }
    )*};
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

    /// This path with `segments` appended in turn.
    pub fn join(&self, segments: impl IntoIterator<Item = Segment>) -> Self {
        let mut joined = self.clone();
        joined.segments.extend(segments);
        joined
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

    /// Whether this path is `around` or goes through it.
    pub fn is_within(&self, around: &Self) -> bool {
        self.segments.starts_with(&around.segments)
    }

    /// Whether any step of this path is the field `name`.
    pub fn has_field(&self, name: &str) -> bool {
        self.segments
            .iter()
            .any(|segment| matches!(segment, Segment::Field(field) if *field == name))
    }

    /// The outermost field this path goes through.
    pub fn first_field(&self) -> Option<&'static str> {
        self.segments.iter().find_map(|segment| match segment {
            Segment::Field(field) => Some(*field),
            _ => None,
        })
    }

    /// This path without its field steps: what holds a problem at a field.
    pub fn without_fields(&self) -> Self {
        let steps = self.segments.iter().copied();
        Self::root().join(steps.take_while(|segment| !matches!(segment, Segment::Field(_))))
    }

    /// Whether any step of this path is the fixed place `name`.
    pub fn has_named(&self, name: &str) -> bool {
        self.segments
            .iter()
            .any(|segment| matches!(segment, Segment::Named(place) if *place == name))
    }

    /// The innermost list entry this path goes through, which need not
    /// be its last step.
    pub fn last_index(&self) -> Option<usize> {
        self.segments
            .iter()
            .rev()
            .find_map(|segment| match segment {
                Segment::Index(index) => Some(*index),
                _ => None,
            })
    }

    outermost_ids! {
        macro_id: Macro, action_id: Action, variable_id: Variable, program_id: Program,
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

    #[test]
    fn steps_are_found_at_any_depth() {
        let action = EntityId::new();
        let path = Path::named("form")
            .child(Segment::Action(action))
            .child(Segment::Field("rows"))
            .child(Segment::Index(1))
            .child(Segment::Index(2))
            .child(Segment::Field("record"));
        assert!(path.has_field("rows") && path.has_field("record"));
        assert_eq!(path.first_field(), Some("rows"), "the outermost field");
        assert!(!path.has_field("form"), "a place is not a field");
        assert_eq!(
            path.without_fields(),
            Path::named("form").child(Segment::Action(action))
        );
        assert!(path.has_named("form") && !path.has_named("rows"));
        assert_eq!(path.last_index(), Some(2), "the innermost entry");
        assert_eq!(path.action_id(), Some(action));
        assert_eq!(path.macro_id(), None);
        assert_eq!(path.program_id(), None);
        assert_eq!(path.variable_id(), None);
    }

    #[test]
    fn an_id_is_the_outermost_of_its_kind() {
        let (outer, inner) = (EntityId::new(), EntityId::new());
        let path = Path::action(outer).child(Segment::Action(inner));
        assert_eq!(path.action_id(), Some(outer));
        let program = EntityId::new();
        let point = Path::root()
            .child(Segment::Program(program))
            .child(Segment::Point(EntityId::new()));
        assert_eq!(point.program_id(), Some(program));
        let id = EntityId::new();
        assert_eq!(Path::macro_(id).macro_id(), Some(id));
        let id = EntityId::new();
        let variable = Path::root().child(Segment::Variable(id));
        assert_eq!(variable.variable_id(), Some(id));
    }
}
