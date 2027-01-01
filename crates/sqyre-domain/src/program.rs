//! A program and the entities it holds: items, points and search areas per
//! screen resolution, masks, atlases and overlay buttons. Each is a serde
//! type with `#[derive(Fields)]`; an entity is written only under its name,
//! as the key of its kind's mapping ([`Entities`]).

use crate::action::fields::{FieldKind, FieldMut, FieldRef, FieldType, KeyedRows};
use crate::{
    kind, EntityId, EntityKind, EntityName, FieldId, Fields, Kind, MapKey, MaskShape, MousePath,
    NameKey, OverlayButton, Percent, ProgramEntityKind, ScalarValue, TagName, Unused, Visit,
};
use serde::de::{Error as _, MapAccess, Visitor};
use serde::ser::SerializeMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;
use std::fmt;
use std::marker::PhantomData;
use std::num::NonZeroU32;
use std::str::FromStr;
use std::sync::Arc;
use thiserror::Error;

/// A program's entities of one kind, in name order. Each is written only
/// under its name, the key of the kind's mapping: one spelling per entity.
/// A name written twice fails to read; names that differ only in case both
/// read, side by side, for the library to report ([`Entities::twins`]).
/// Each entity gets an [`EntityId`] when it is read or added, kept while it
/// is replaced under its name.
///
/// A copy shares each value with the original until one of them changes it,
/// so copying a library to change one macro copies one macro.
#[derive(Clone)]
pub struct Entities<K: Kind, T> {
    /// Sorted by name key, then by spelling.
    entries: Vec<Entry<K, T>>,
}

#[derive(Clone)]
struct Entry<K: Kind, T> {
    id: EntityId<K>,
    name: EntityName<K>,
    value: Arc<T>,
}

impl<K: Kind, T> Entry<K, T> {
    fn new(name: EntityName<K>, value: T) -> Self {
        Self {
            id: EntityId::new(),
            name,
            value: Arc::new(value),
        }
    }
}

impl<K: Kind, T> Entities<K, T> {
    pub const fn new() -> Self {
        Self {
            entries: Vec::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Each entity and its name, in name order.
    pub fn iter(&self) -> impl Iterator<Item = (&EntityName<K>, &T)> {
        self.entries.iter().map(|e| (&e.name, &*e.value))
    }

    /// Hands each entity to `change`, which says whether it changed it: one
    /// it did not change stays shared with the copies of this collection.
    pub fn change_each(&mut self, mut change: impl FnMut(&EntityName<K>, &mut T) -> bool)
    where
        T: Clone,
    {
        for e in &mut self.entries {
            if let Some(value) = Arc::get_mut(&mut e.value) {
                change(&e.name, value);
                continue;
            }
            let mut value = T::clone(&e.value);
            if change(&e.name, &mut value) {
                e.value = Arc::new(value);
            }
        }
    }

    /// The entity whose name has `key`.
    pub fn get(&self, key: &NameKey) -> Option<&T> {
        self.position(key).map(|i| &*self.entries[i].value)
    }

    pub fn get_mut(&mut self, key: &NameKey) -> Option<&mut T>
    where
        T: Clone,
    {
        self.position(key)
            .map(|i| Arc::make_mut(&mut self.entries[i].value))
    }

    /// The name, as spelled, of the entity whose name has `key`.
    pub fn name(&self, key: &NameKey) -> Option<&EntityName<K>> {
        self.position(key).map(|i| &self.entries[i].name)
    }

    /// The identity of the entity whose name has `key`.
    pub fn id(&self, key: &NameKey) -> Option<EntityId<K>> {
        self.position(key).map(|i| self.entries[i].id)
    }

    /// The entity with identity `id`, and its name.
    pub fn by_id(&self, id: EntityId<K>) -> Option<(&EntityName<K>, &T)> {
        self.entries
            .iter()
            .find(|e| e.id == id)
            .map(|e| (&e.name, &*e.value))
    }

    /// The entity with identity `id`, to change in place.
    pub fn by_id_mut(&mut self, id: EntityId<K>) -> Option<&mut T>
    where
        T: Clone,
    {
        self.entries
            .iter_mut()
            .find(|e| e.id == id)
            .map(|e| Arc::make_mut(&mut e.value))
    }

    /// Adds `value` as `name` with a new identity, which it returns; `None`
    /// when `name`'s key is taken, changing nothing.
    pub fn add(&mut self, name: EntityName<K>, value: T) -> Option<EntityId<K>> {
        if self.contains(name.key()) {
            return None;
        }
        let entry = Entry::new(name, value);
        let id = entry.id;
        let at = self
            .entries
            .partition_point(|e| Self::before(&e.name, &entry.name));
        self.entries.insert(at, entry);
        Some(id)
    }
    /// Gives the entity with identity `id` the name `name`, keeping its
    /// identity, and returns its old name. `None` when there is no such
    /// entity, or another holds `name`'s key; nothing changes then.
    pub fn rename(&mut self, id: EntityId<K>, name: EntityName<K>) -> Option<EntityName<K>> {
        let i = self.entries.iter().position(|e| e.id == id)?;
        if self.position(name.key()).is_some_and(|j| j != i) {
            return None;
        }
        let mut entry = self.entries.remove(i);
        let old = std::mem::replace(&mut entry.name, name);
        let at = self
            .entries
            .partition_point(|e| Self::before(&e.name, &entry.name));
        self.entries.insert(at, entry);
        Some(old)
    }
    /// Each entity with its identity and name, in name order.
    pub fn entries(&self) -> impl Iterator<Item = (EntityId<K>, &EntityName<K>, &T)> {
        self.entries.iter().map(|e| (e.id, &e.name, &*e.value))
    }

    /// The value of the entity with identity `id`, as copies of this
    /// collection share it: while two hold the same one, neither has changed
    /// it.
    pub fn shared(&self, id: EntityId<K>) -> Option<&Arc<T>> {
        let entry = self.entries.iter().find(|e| e.id == id)?;
        Some(&entry.value)
    }

    /// Puts `value` back as `name` with the identity `id` it had; `false`,
    /// changing nothing, when `name`'s key or `id` is held.
    pub fn put_back(&mut self, id: EntityId<K>, name: EntityName<K>, value: T) -> bool {
        if self.contains(name.key()) || self.entries.iter().any(|e| e.id == id) {
            return false;
        }
        let at = self
            .entries
            .partition_point(|e| Self::before(&e.name, &name));
        let value = Arc::new(value);
        self.entries.insert(at, Entry { id, name, value });
        true
    }
    /// Gives every entity a new identity: a copy's entities are not the
    /// originals.
    pub fn renew_ids(&mut self) {
        for e in &mut self.entries {
            e.id = EntityId::new();
        }
    }
    /// Takes out the entity with identity `id`, with its name.
    pub fn remove_by_id(&mut self, id: EntityId<K>) -> Option<(EntityName<K>, T)>
    where
        T: Clone,
    {
        let i = self.entries.iter().position(|e| e.id == id)?;
        let e = self.entries.remove(i);
        Some((e.name, Arc::unwrap_or_clone(e.value)))
    }
    /// Whether an entity's name has `key`.
    pub fn contains(&self, key: &NameKey) -> bool {
        self.position(key).is_some()
    }

    /// Adds `value` as `name` with a new identity, or replaces the entity
    /// with `name`'s key (keeping its spelling and identity) and returns it.
    pub fn insert(&mut self, name: EntityName<K>, value: T) -> Option<T>
    where
        T: Clone,
    {
        match self.position(name.key()) {
            Some(i) => {
                let old = std::mem::replace(&mut self.entries[i].value, Arc::new(value));
                Some(Arc::unwrap_or_clone(old))
            }
            None => {
                let at = self
                    .entries
                    .partition_point(|e| Self::before(&e.name, &name));
                self.entries.insert(at, Entry::new(name, value));
                None
            }
        }
    }

    /// Takes out the entity whose name has `key`, with its spelling.
    pub fn remove(&mut self, key: &NameKey) -> Option<(EntityName<K>, T)>
    where
        T: Clone,
    {
        self.position(key).map(|i| {
            let e = self.entries.remove(i);
            (e.name, Arc::unwrap_or_clone(e.value))
        })
    }

    /// Pairs of names that differ only in case (or spacing): one entity
    /// twice, which the library reports.
    pub fn twins(&self) -> Vec<[&EntityName<K>; 2]> {
        self.entries
            .windows(2)
            .filter(|pair| pair[0].name == pair[1].name)
            .map(|pair| [&pair[0].name, &pair[1].name])
            .collect()
    }

    fn position(&self, key: &NameKey) -> Option<usize> {
        let at = self.entries.partition_point(|e| e.name.key() < key);
        (self.entries.get(at).is_some_and(|e| e.name.key() == key)).then_some(at)
    }

    /// The order entries are kept in: by key, then by spelling.
    fn before(a: &EntityName<K>, b: &EntityName<K>) -> bool {
        (a.key(), a.as_str()) < (b.key(), b.as_str())
    }

    fn sort(&mut self) {
        self.entries
            .sort_by(|a, b| (a.name.key(), a.name.as_str()).cmp(&(b.name.key(), b.name.as_str())));
    }
}

impl<K: Kind, T> Default for Entities<K, T> {
    fn default() -> Self {
        Self::new()
    }
}

/// Contents only: two collections are equal when they hold the same names,
/// spelled the same, with equal values. Identities are who an entity is
/// while Sqyre runs, not what it holds, so a reload equals what was saved.
impl<K: Kind, T: PartialEq> PartialEq for Entities<K, T> {
    fn eq(&self, other: &Self) -> bool {
        self.entries.len() == other.entries.len()
            && self
                .entries
                .iter()
                .zip(&other.entries)
                .all(|(a, b)| a.name.as_str() == b.name.as_str() && a.value == b.value)
    }
}

/// Keeps every entry, twins included, in name order, each with a new
/// identity.
impl<K: Kind, T> FromIterator<(EntityName<K>, T)> for Entities<K, T> {
    fn from_iter<I: IntoIterator<Item = (EntityName<K>, T)>>(iter: I) -> Self {
        let mut out = Self {
            entries: iter
                .into_iter()
                .map(|(name, value)| Entry::new(name, value))
                .collect(),
        };
        out.sort();
        out
    }
}

impl<K: Kind, T: fmt::Debug> fmt::Debug for Entities<K, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map()
            .entries(self.entries.iter().map(|e| (e.name.as_str(), &e.value)))
            .finish()
    }
}

impl<K: Kind, T: Serialize> Serialize for Entities<K, T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.entries.len()))?;
        for e in &self.entries {
            map.serialize_entry(e.name.as_str(), &*e.value)?;
        }
        map.end()
    }
}

impl<'de, K: Kind, T: Deserialize<'de>> Deserialize<'de> for Entities<K, T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Entries<K, T>(PhantomData<fn() -> (K, T)>);

        impl<'de, K: Kind, T: Deserialize<'de>> Visitor<'de> for Entries<K, T> {
            type Value = Entities<K, T>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "a mapping from each {} name", K::KIND.spec().noun)
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut entries: Vec<(EntityName<K>, T)> = Vec::new();
                while let Some(name) = map.next_key::<String>()? {
                    if entries.iter().any(|(n, _)| n.as_str() == name) {
                        return Err(A::Error::custom(format!("\"{name}\" is written twice")));
                    }
                    entries.push((EntityName::new(name), map.next_value()?));
                }
                Ok(entries.into_iter().collect())
            }
        }

        deserializer.deserialize_map(Entries(PhantomData))
    }
}

#[diagnostic::do_not_recommend]
impl<K: Kind, T: Fields + Visit + fmt::Debug + Clone> FieldType for Entities<K, T> {
    const KIND: FieldKind = FieldKind::Keyed(MapKey::Name(K::KIND), T::FIELDS);
    fn field_ref(&self) -> FieldRef<'_> {
        FieldRef::Keyed(self)
    }
    fn field_mut(&mut self) -> FieldMut<'_> {
        FieldMut::Keyed(self)
    }
}

impl<K: Kind, T: Visit + fmt::Debug + Clone> KeyedRows for Entities<K, T> {
    fn len(&self) -> usize {
        self.entries.len()
    }
    fn key(&self, i: usize) -> String {
        self.entries[i].name.as_str().to_string()
    }
    fn row(&self, i: usize) -> &dyn Visit {
        &*self.entries[i].value
    }
    fn row_mut(&mut self, i: usize) -> &mut dyn Visit {
        let value: &mut T = Arc::make_mut(&mut self.entries[i].value);
        value
    }
}

/// A screen resolution, written `1920x1080`: the key a program's
/// coordinates are kept under.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Resolution {
    pub width: NonZeroU32,
    pub height: NonZeroU32,
}

/// Text that is not a resolution.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
#[error("\"{0}\" is not a resolution such as 1920x1080")]
pub struct ResolutionError(String);

impl Resolution {
    pub const fn new(width: NonZeroU32, height: NonZeroU32) -> Self {
        Self { width, height }
    }
}

impl fmt::Display for Resolution {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}x{}", self.width, self.height)
    }
}

impl FromStr for Resolution {
    type Err = ResolutionError;

    /// `{width}x{height}`, each a whole number from 1.
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let bad = || ResolutionError(text.to_string());
        let (w, h) = text.split_once('x').ok_or_else(bad)?;
        let side = |s: &str| {
            s.bytes()
                .all(|b| b.is_ascii_digit())
                .then(|| s.parse().ok())
                .flatten()
                .ok_or_else(bad)
        };
        Ok(Self::new(side(w)?, side(h)?))
    }
}

impl Serialize for Resolution {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Resolution {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(D::Error::custom)
    }
}

#[diagnostic::do_not_recommend]
impl<T: Fields + Visit + fmt::Debug> FieldType for BTreeMap<Resolution, T> {
    const KIND: FieldKind = FieldKind::Keyed(MapKey::Resolution, T::FIELDS);
    fn field_ref(&self) -> FieldRef<'_> {
        FieldRef::Keyed(self)
    }
    fn field_mut(&mut self) -> FieldMut<'_> {
        FieldMut::Keyed(self)
    }
}

impl<T: Visit + fmt::Debug> KeyedRows for BTreeMap<Resolution, T> {
    fn len(&self) -> usize {
        BTreeMap::len(self)
    }
    fn key(&self, i: usize) -> String {
        self.keys().nth(i).expect("row in range").to_string()
    }
    fn row(&self, i: usize) -> &dyn Visit {
        self.values().nth(i).expect("row in range")
    }
    fn row_mut(&mut self, i: usize) -> &mut dyn Visit {
        self.values_mut().nth(i).expect("row in range")
    }
}

/// Whole numbers from 1, written as plain numbers.
macro_rules! positive {
    ($($(#[$doc:meta])* $Name:ident, $one:ident, $is_one:ident;)+) => {$(
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $Name(NonZeroU32);

        impl $Name {
            pub const $one: Self = Self(NonZeroU32::MIN);

            pub const fn new(n: NonZeroU32) -> Self {
                Self(n)
            }

            pub const fn get(self) -> u32 {
                self.0.get()
            }

            /// Whether it is 1, which serde leaves out.
            pub fn $is_one(&self) -> bool {
                *self == Self::$one
            }
        }

        impl Default for $Name {
            fn default() -> Self {
                Self::$one
            }
        }

    )+};
}

/// Whole numbers from 1 a form edits as numbers.
macro_rules! number_fields {
    ($($Name:ident),+) => {$(
        impl FieldType for $Name {
            const KIND: FieldKind = FieldKind::Positive;
            fn field_ref(&self) -> FieldRef<'_> {
                FieldRef::Positive(self.get())
            }
            fn field_mut(&mut self) -> FieldMut<'_> {
                FieldMut::Positive(&mut self.0)
            }
        }
    )+};
}

positive! {
    /// A monitor, counted from 1 in the desktop's monitor order.
    MonitorSlot, FIRST, is_first;
    /// A number of grid rows or columns.
    GridSize, ONE, is_one;
    /// How many of an item one cell holds.
    StackSize, ONE, is_one;
}

number_fields!(GridSize, StackSize);

crate::wire_default! {
    /// A display scale nothing was recorded at.
    pub(crate) DisplayScale: f64 = 1.0
}

crate::wire_default! {
    /// A mask's centre: the middle of the image.
    pub(crate) MaskCenter: Percent<i32> = Percent(50)
}

/// A program: the window it is, and its entities.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, crate::Fields)]
pub struct Program {
    /// Which window the program is, and its tags.
    #[serde(flatten)]
    pub meta: ProgramMeta,
    /// The things Image Search looks for.
    #[serde(default, skip_serializing_if = "Entities::is_empty")]
    pub items: Entities<kind::Item, Item>,
    /// Points and search areas, per screen resolution.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub coordinates: BTreeMap<Resolution, Coordinates>,
    /// Recorded movements of the mouse; each one's steps are in its file.
    #[serde(
        rename = "mousepaths",
        default,
        skip_serializing_if = "Entities::is_empty"
    )]
    pub mouse_paths: Entities<kind::MousePath, MousePath>,
    /// Shapes left out of an item's images when matching.
    #[serde(default, skip_serializing_if = "Entities::is_empty")]
    pub masks: Entities<kind::Mask, Mask>,
    /// Points and search areas Navigate Select walks together.
    #[serde(default, skip_serializing_if = "Entities::is_empty")]
    pub atlases: Entities<kind::Atlas, Atlas>,
    /// On-screen buttons, each named after the macro it starts.
    #[serde(
        rename = "overlaybuttons",
        default,
        skip_serializing_if = "Entities::is_empty"
    )]
    pub overlay_buttons: Entities<kind::OverlayButton, OverlayButton>,
}

impl Unused for Program {}

impl Program {
    /// Gives every entity of the program a new identity: a copy's entities
    /// are not the originals.
    pub fn renew_ids(&mut self) {
        self.items.renew_ids();
        self.mouse_paths.renew_ids();
        self.masks.renew_ids();
        self.atlases.renew_ids();
        self.overlay_buttons.renew_ids();
        for c in self.coordinates.values_mut() {
            c.points.renew_ids();
            c.search_areas.renew_ids();
        }
    }

    /// The recordings in the order a name is looked up in them: the one made
    /// at the `live` resolution, then the others.
    pub fn recordings(&self, live: Option<Resolution>) -> impl Iterator<Item = &Coordinates> {
        let preferred = live.and_then(|res| self.coordinates.get(&res));
        let others = self
            .coordinates
            .iter()
            .filter(move |(res, _)| Some(**res) != live)
            .map(|(_, coordinates)| coordinates);
        preferred.into_iter().chain(others)
    }
}

/// A program's own settings: which window it is, and its tags. Its
/// entities are not among them; they change one by one.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, crate::Fields)]
pub struct ProgramMeta {
    /// The executable of the program's window, picked from a running window;
    /// empty matches the window by the program's name.
    #[serde(
        rename = "processpath",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    #[field(label = "Process")]
    pub process_path: String,
    /// The title of the window picked with the process; both must match.
    #[serde(
        rename = "windowtitle",
        default,
        skip_serializing_if = "String::is_empty"
    )]
    pub window_title: String,
    /// Macro tags whose hotkeys work while the program is in front, beside
    /// the program's own name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[field(kind = Tags(crate::EntityKind::Macro))]
    pub tags: Vec<TagName>,
}

impl Unused for ProgramMeta {}

/// A program's points and search areas at one screen resolution.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, crate::Fields)]
pub struct Coordinates {
    /// The display scale (DPI / 96) they were recorded at.
    #[serde(
        default = "DisplayScale::value",
        skip_serializing_if = "DisplayScale::is"
    )]
    pub scale: f64,
    /// Single pixels to click or read.
    #[serde(default, skip_serializing_if = "Entities::is_empty")]
    pub points: Entities<kind::Point, Point>,
    /// Rectangles to search, each a grid of cells.
    #[serde(
        rename = "searchareas",
        default,
        skip_serializing_if = "Entities::is_empty"
    )]
    pub search_areas: Entities<kind::SearchArea, SearchArea>,
}

impl Default for Coordinates {
    fn default() -> Self {
        Self {
            scale: DisplayScale::value(),
            points: Entities::new(),
            search_areas: Entities::new(),
        }
    }
}

impl Unused for Coordinates {}

impl Coordinates {
    /// Where a position recorded here, in pixels from its monitor's corner,
    /// is on a desktop shown at `live_scale` with that corner at `origin`.
    pub fn on_desktop(
        &self,
        (x, y): (i32, i32),
        live_scale: f64,
        origin: (i32, i32),
    ) -> (i32, i32) {
        let recorded = if self.scale > 0.0 { self.scale } else { 1.0 };
        let factor = live_scale / recorded;
        let (x, y) = if (factor - 1.0).abs() < f64::EPSILON {
            (x, y)
        } else {
            (
                (f64::from(x) * factor).round() as i32,
                (f64::from(y) * factor).round() as i32,
            )
        };
        (origin.0 + x, origin.1 + y)
    }
}

/// One pixel on a monitor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, crate::Fields)]
pub struct Point {
    /// The monitor the point is on; x and y count from its top-left corner.
    #[serde(default, skip_serializing_if = "MonitorSlot::is_first")]
    pub monitor: MonitorSlot,
    /// Pixels from the monitor's left edge.
    #[field(kind = NumberExpr)]
    pub x: ScalarValue,
    /// Pixels from the monitor's top edge.
    #[field(kind = NumberExpr)]
    pub y: ScalarValue,
}

impl Default for Point {
    fn default() -> Self {
        Self {
            monitor: MonitorSlot::FIRST,
            x: ScalarValue::Int(0),
            y: ScalarValue::Int(0),
        }
    }
}

impl Unused for Point {}

/// A rectangle on a monitor, split into a grid of cells.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, crate::Fields)]
pub struct SearchArea {
    /// The monitor the area is on; its corners count from the monitor's
    /// top-left corner.
    #[serde(default, skip_serializing_if = "MonitorSlot::is_first")]
    pub monitor: MonitorSlot,
    /// Pixels from the monitor's left edge to the area's.
    #[serde(rename = "leftx")]
    #[field(label = "Left", kind = NumberExpr, section = "Edges")]
    pub left_x: ScalarValue,
    /// Pixels from the monitor's top edge to the area's.
    #[serde(rename = "topy")]
    #[field(label = "Top", kind = NumberExpr)]
    pub top_y: ScalarValue,
    /// Pixels from the monitor's left edge to the area's right edge.
    #[serde(rename = "rightx")]
    #[field(label = "Right", kind = NumberExpr)]
    pub right_x: ScalarValue,
    /// Pixels from the monitor's top edge to the area's bottom edge.
    #[serde(rename = "bottomy")]
    #[field(label = "Bottom", kind = NumberExpr)]
    pub bottom_y: ScalarValue,
    /// The grid's rows.
    #[serde(default, skip_serializing_if = "GridSize::is_one")]
    #[field(section = "Grid")]
    pub rows: GridSize,
    /// The grid's columns.
    #[serde(default, skip_serializing_if = "GridSize::is_one")]
    pub cols: GridSize,
}

impl Default for SearchArea {
    fn default() -> Self {
        Self {
            monitor: MonitorSlot::FIRST,
            left_x: ScalarValue::Int(0),
            top_y: ScalarValue::Int(0),
            right_x: ScalarValue::Int(100),
            bottom_y: ScalarValue::Int(100),
            rows: GridSize::ONE,
            cols: GridSize::ONE,
        }
    }
}

impl Unused for SearchArea {}

/// A thing Image Search looks for, by its images.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, crate::Fields)]
pub struct Item {
    /// The mask left out of the item's images when matching; none for no
    /// mask.
    #[serde(default, skip_serializing_if = "EntityName::is_empty")]
    pub mask: EntityName<kind::Mask>,
    /// The most of the item one cell holds, set as `StackMax` when found.
    #[serde(
        rename = "stackmax",
        default,
        skip_serializing_if = "StackSize::is_one"
    )]
    #[field(section = "Size")]
    pub stack_max: StackSize,
    /// The grid rows the item covers.
    #[serde(default, skip_serializing_if = "GridSize::is_one")]
    pub rows: GridSize,
    /// The grid columns the item covers.
    #[serde(default, skip_serializing_if = "GridSize::is_one")]
    pub cols: GridSize,
    /// Tags Image Search can find the item by.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[field(section = "Grouping")]
    pub tags: Vec<TagName>,
}

impl Unused for Item {}

/// A shape left out of an item's images when matching (or, inverse, the
/// only part kept).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, crate::Fields)]
pub struct Mask {
    /// A rectangle or a circle.
    #[serde(default, skip_serializing_if = "crate::is_default")]
    pub shape: MaskShape,
    /// The centre's distance from the image's left edge, in percent of its
    /// width.
    #[serde(
        rename = "centerx",
        default = "MaskCenter::value",
        skip_serializing_if = "MaskCenter::is"
    )]
    #[field(label = "Centre x", kind = Bounded(Bounded::MASK_PERCENT), section = "Geometry")]
    pub center_x: Percent<i32>,
    /// The centre's distance from the image's top edge, in percent of its
    /// height.
    #[serde(
        rename = "centery",
        default = "MaskCenter::value",
        skip_serializing_if = "MaskCenter::is"
    )]
    #[field(label = "Centre y", kind = Bounded(Bounded::MASK_PERCENT))]
    pub center_y: Percent<i32>,
    /// The rectangle's width, in percent of the image's width.
    #[serde(default, skip_serializing_if = "crate::is_default")]
    #[field(label = "Width", kind = Bounded(Bounded::MASK_PERCENT))]
    pub base: Percent<i32>,
    /// The rectangle's height, in percent of the image's height.
    #[serde(default, skip_serializing_if = "crate::is_default")]
    #[field(kind = Bounded(Bounded::MASK_PERCENT))]
    pub height: Percent<i32>,
    /// The circle's radius, in percent of the image's shorter side.
    #[serde(default, skip_serializing_if = "crate::is_default")]
    #[field(kind = Bounded(Bounded::MASK_PERCENT))]
    pub radius: Percent<i32>,
    /// Keep only the shape, leaving out the rest of the image.
    #[serde(default, skip_serializing_if = "crate::is_default")]
    pub inverse: bool,
}

impl Default for Mask {
    fn default() -> Self {
        Self {
            shape: MaskShape::default(),
            center_x: MaskCenter::value(),
            center_y: MaskCenter::value(),
            base: Percent::default(),
            height: Percent::default(),
            radius: Percent::default(),
            inverse: false,
        }
    }
}

impl Unused for Mask {
    /// A rectangle has no radius; a circle has no width or height.
    fn unused(&self, field: FieldId<Self>) -> bool {
        match self.shape {
            MaskShape::Rectangle => field == Self::RADIUS,
            MaskShape::Circle => field == Self::BASE || field == Self::HEIGHT,
        }
    }
}

/// Points and search areas Navigate Select walks together, in order.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, crate::Fields)]
pub struct Atlas {
    /// Its points and search areas, in walk order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<AtlasMember>,
}

impl Atlas {
    /// The members Navigate Select walks, in order.
    pub fn enabled_members(&self) -> impl Iterator<Item = &AtlasTarget> {
        self.members.iter().filter(|m| m.enabled).map(|m| &m.target)
    }
}

impl Unused for Atlas {}

/// One point or search area of an atlas.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, crate::Fields)]
pub struct AtlasMember {
    /// The point or search area.
    #[serde(flatten, with = "atlas_target")]
    #[field(label = "Member")]
    pub target: AtlasTarget,
    /// Navigate Select walks the member; off keeps it in the atlas but
    /// skips it.
    #[serde(default = "crate::On::value", skip_serializing_if = "crate::On::is")]
    pub enabled: bool,
}

impl Unused for AtlasMember {}

impl Default for AtlasMember {
    fn default() -> Self {
        Self {
            target: AtlasTarget::Point(EntityName::default()),
            enabled: crate::On::value(),
        }
    }
}

/// What an atlas member is: a point or a search area of the program,
/// written `point: Name` or `searcharea: Name`, since a point and a search
/// area may share a name.
#[derive(Debug, Clone, PartialEq, Eq, crate::Fields)]
pub enum AtlasTarget {
    /// A point.
    Point(EntityName<kind::Point>),
    /// A search area, every cell of it.
    SearchArea(EntityName<kind::SearchArea>),
}

impl AtlasTarget {
    /// The member's name, as written.
    pub fn name(&self) -> &str {
        match self {
            Self::Point(name) => name.as_str(),
            Self::SearchArea(name) => name.as_str(),
        }
    }

    /// What kind of entity the member is.
    pub fn kind(&self) -> ProgramEntityKind {
        match self {
            Self::Point(_) => ProgramEntityKind::Point,
            Self::SearchArea(_) => ProgramEntityKind::SearchArea,
        }
    }
}

/// "point Close", "search area Inventory": the kind's noun and the name.
impl fmt::Display for AtlasTarget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let noun = EntityKind::Of(self.kind()).spec().noun;
        write!(f, "{noun} {}", self.name())
    }
}

/// A written atlas member that does not name exactly one point or search
/// area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum AtlasMemberError {
    #[error("an atlas member names a point or a search area")]
    NoTarget,
    #[error("an atlas member names a point or a search area, not both")]
    TwoTargets,
}

/// An [`AtlasTarget`] as written beside the member's other keys: exactly
/// one of `point` and `searcharea`.
mod atlas_target {
    use super::{AtlasMemberError, AtlasTarget};
    use crate::{kind, EntityName};
    use serde::de::Error as _;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    struct Written {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        point: Option<EntityName<kind::Point>>,
        #[serde(
            rename = "searcharea",
            default,
            skip_serializing_if = "Option::is_none"
        )]
        search_area: Option<EntityName<kind::SearchArea>>,
    }

    pub fn serialize<S: Serializer>(target: &AtlasTarget, s: S) -> Result<S::Ok, S::Error> {
        let (point, search_area) = match target {
            AtlasTarget::Point(name) => (Some(name.clone()), None),
            AtlasTarget::SearchArea(name) => (None, Some(name.clone())),
        };
        Written { point, search_area }.serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<AtlasTarget, D::Error> {
        let w = Written::deserialize(d)?;
        match (w.point, w.search_area) {
            (Some(name), None) => Ok(AtlasTarget::Point(name)),
            (None, Some(name)) => Ok(AtlasTarget::SearchArea(name)),
            (None, None) => Err(D::Error::custom(AtlasMemberError::NoTarget)),
            (Some(_), Some(_)) => Err(D::Error::custom(AtlasMemberError::TwoTargets)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Bounded, FieldSpec};

    fn names(e: &Entities<kind::Item, i32>) -> Vec<&str> {
        e.iter().map(|(n, _)| n.as_str()).collect()
    }

    #[test]
    fn a_copy_shares_what_neither_changes() {
        let mut e: Entities<kind::Item, i32> = Entities::new();
        let ids = ["Apple", "Bag", "Coin"].map(|n| e.add(EntityName::new(n), 1).unwrap());
        let mut copy = e.clone();
        copy.change_each(|name, value| {
            // Said to be unchanged, so not kept.
            *value += 1;
            name.as_str() == "Bag"
        });
        *copy.by_id_mut(ids[2]).unwrap() = 9;
        let shared =
            |i: usize| Arc::ptr_eq(e.shared(ids[i]).unwrap(), copy.shared(ids[i]).unwrap());
        assert_eq!([0, 1, 2].map(shared), [true, false, false]);
        let values = |e: &Entities<kind::Item, i32>| e.iter().map(|(_, v)| *v).collect::<Vec<_>>();
        assert_eq!(values(&e), [1, 1, 1]);
        assert_eq!(values(&copy), [1, 2, 9]);
        copy.remove_by_id(ids[0]);
        assert_eq!(e.get(&NameKey::of("apple")), Some(&1));
    }

    #[test]
    fn an_entity_keeps_its_identity_through_a_rename() {
        let mut e: Entities<kind::Item, i32> = Entities::new();
        let bag = e.add(EntityName::new("Bag"), 1).unwrap();
        let apple = e.add(EntityName::new("Apple"), 2).unwrap();
        assert_eq!(
            e.add(EntityName::new("BAG"), 3),
            None,
            "a taken key is refused"
        );
        assert_eq!(
            e.rename(bag, EntityName::new("apple")),
            None,
            "onto another's key"
        );
        assert_eq!(
            e.rename(bag, EntityName::new("BAG")).unwrap().as_str(),
            "Bag"
        );
        assert_eq!(
            e.rename(bag, EntityName::new("Sack")).unwrap().as_str(),
            "BAG"
        );
        assert_eq!(names(&e), ["Apple", "Sack"]);
        assert_eq!(e.id(&NameKey::of("sack")), Some(bag));
        *e.by_id_mut(apple).unwrap() = 5;
        let (name, value) = e.remove_by_id(bag).unwrap();
        assert!(
            e.put_back(bag, name.clone(), value),
            "back under its identity"
        );
        assert!(
            !e.put_back(bag, EntityName::new("Other"), 9),
            "its identity is held"
        );
        assert!(!e.put_back(EntityId::new(), name, 9), "its name is held");
        assert_eq!(
            e.entries().map(|(id, _, _)| id).collect::<Vec<_>>(),
            [apple, bag]
        );
        assert_eq!(
            e.remove_by_id(apple).map(|(n, v)| (n.to_string(), v)),
            Some(("Apple".into(), 5))
        );
        assert_eq!(names(&e), ["Sack"]);
    }

    #[test]
    fn entities_keep_name_order_and_report_twins() {
        let mut items: Entities<kind::Item, i32> = [("bag", 1), ("Apple", 2), ("Bag", 3)]
            .into_iter()
            .map(|(n, v)| (EntityName::new(n), v))
            .collect();
        assert_eq!(names(&items), ["Apple", "Bag", "bag"]);
        let twins: Vec<_> = items
            .twins()
            .into_iter()
            .map(|[a, b]| (a.as_str(), b.as_str()))
            .collect();
        assert_eq!(twins, [("Bag", "bag")]);

        assert_eq!(items.insert(EntityName::new("APPLE"), 9), Some(2));
        assert_eq!(items.get(&NameKey::of("apple")), Some(&9));
        assert_eq!(
            items.name(&NameKey::of(" APPLE")).unwrap().as_str(),
            "Apple"
        );
        assert!(items.contains(&NameKey::of("bag")) && !items.contains(&NameKey::of("bags")));
        assert_eq!(names(&items), ["Apple", "Bag", "bag"]);
        assert_eq!(items.insert(EntityName::new("Coin"), 4), None);
        assert_eq!(names(&items), ["Apple", "Bag", "bag", "Coin"]);
        let (name, value) = items.remove(&NameKey::of("coin")).unwrap();
        assert_eq!((name.as_str(), value), ("Coin", 4));
    }

    #[test]
    fn an_entity_keeps_its_identity_while_it_is_replaced_and_copied() {
        let mut items: Entities<kind::Item, i32> =
            serde_yaml::from_str("Apple: 1\nBag: 2\n").unwrap();
        let apple = items.id(&NameKey::of("apple")).unwrap();
        let bag = items.id(&NameKey::of("bag")).unwrap();
        assert_ne!(apple, bag);

        items.insert(EntityName::new("APPLE"), 9);
        assert_eq!(items.id(&NameKey::of("apple")), Some(apple));
        let (name, value) = items.by_id(apple).unwrap();
        assert_eq!((name.as_str(), *value), ("Apple", 9));

        let copy = items.clone();
        assert_eq!(copy.id(&NameKey::of("bag")), Some(bag));

        items.remove(&NameKey::of("apple"));
        assert!(items.by_id(apple).is_none());
        items.insert(EntityName::new("Apple"), 9);
        assert_ne!(items.id(&NameKey::of("apple")), Some(apple));
    }

    #[test]
    fn entities_read_again_equal_what_was_written() {
        let items: Entities<kind::Item, i32> = serde_yaml::from_str("Apple: 1\nBag: 2\n").unwrap();
        let again: Entities<kind::Item, i32> =
            serde_yaml::from_str(&serde_yaml::to_string(&items).unwrap()).unwrap();
        assert_ne!(
            items.id(&NameKey::of("apple")),
            again.id(&NameKey::of("apple"))
        );
        assert_eq!(items, again);
        let respelled: Entities<kind::Item, i32> =
            serde_yaml::from_str("apple: 1\nBag: 2\n").unwrap();
        assert_ne!(items, respelled);
    }

    #[test]
    fn a_name_is_read_once_and_written_only_as_the_key() {
        let items: Entities<kind::Item, i32> = serde_yaml::from_str("Bag: 1\nbag: 2\n").unwrap();
        assert_eq!(items.twins().len(), 1);
        assert_eq!(serde_yaml::to_string(&items).unwrap(), "Bag: 1\nbag: 2\n");
        assert!(serde_yaml::from_str::<Entities<kind::Item, i32>>("Bag: 1\nBag: 2\n").is_err());
    }

    #[test]
    fn resolutions_are_two_whole_numbers_from_one() {
        let r: Resolution = "1920x1080".parse().unwrap();
        assert_eq!(r.to_string(), "1920x1080");
        assert!("1280x720".parse::<Resolution>().unwrap() < r);
        for bad in [
            "",
            "1920",
            "0x1080",
            "1920X1080",
            "+1x2",
            "1x",
            "x1",
            "1x2x3",
            " 1x2",
        ] {
            assert!(bad.parse::<Resolution>().is_err(), "{bad:?}");
        }
    }

    #[test]
    fn an_atlas_member_names_one_point_or_search_area() {
        let read = |y: &str| serde_yaml::from_str::<AtlasMember>(y).map_err(|e| e.to_string());
        let member = read("searcharea: Inventory\nenabled: false\n").unwrap();
        assert_eq!(
            member.target,
            AtlasTarget::SearchArea(EntityName::new("Inventory"))
        );
        assert!(!member.enabled);
        assert!(read("enabled: false\n")
            .unwrap_err()
            .contains(&AtlasMemberError::NoTarget.to_string()));
        assert!(read("point: P\nsearcharea: S\n")
            .unwrap_err()
            .contains(&AtlasMemberError::TwoTargets.to_string()));
        let atlas = Atlas {
            members: vec![
                member,
                AtlasMember {
                    target: AtlasTarget::Point(EntityName::new("Close")),
                    enabled: true,
                },
            ],
        };
        let walked: Vec<_> = atlas.enabled_members().cloned().collect();
        assert_eq!(walked, [AtlasTarget::Point(EntityName::new("Close"))]);
    }

    #[test]
    fn a_masks_geometry_is_whole_percentages() {
        let bounded = |field: &&FieldSpec| field.kind == FieldKind::Bounded(Bounded::MASK_PERCENT);
        let keys: Vec<_> = Mask::FIELDS.iter().filter(bounded).map(|f| f.key).collect();
        assert_eq!(keys, ["centerx", "centery", "base", "height", "radius"]);
        assert!(serde_yaml::from_str::<Mask>("base: 30").is_ok());
        for text in ["base: 12.5", "base: '{x}'"] {
            assert!(serde_yaml::from_str::<Mask>(text).is_err(), "{text}");
        }
    }

    #[test]
    fn a_mask_leaves_unused_what_its_shape_has_not() {
        let mut mask = Mask::default();
        assert!(mask.unused(Mask::RADIUS));
        assert!(!mask.unused(Mask::BASE) && !mask.unused(Mask::HEIGHT));
        mask.shape = MaskShape::Circle;
        assert!(!mask.unused(Mask::RADIUS));
        assert!(mask.unused(Mask::BASE) && mask.unused(Mask::HEIGHT));
        assert!(mask.ignores(&Mask::BASE));
    }

    #[test]
    fn the_live_resolutions_recording_comes_first_and_each_comes_once() {
        let at = |w: u32, h: u32| {
            let side = |n| NonZeroU32::new(n).unwrap();
            Resolution::new(side(w), side(h))
        };
        let mut program = Program::default();
        for (res, scale) in [(at(800, 600), 1.0), (at(1920, 1080), 2.0)] {
            let recorded = Coordinates {
                scale,
                ..Default::default()
            };
            program.coordinates.insert(res, recorded);
        }
        let order = |live| -> Vec<f64> { program.recordings(live).map(|c| c.scale).collect() };
        assert_eq!(order(Some(at(1920, 1080))), [2.0, 1.0]);
        assert_eq!(order(Some(at(640, 480))), [1.0, 2.0], "not recorded at");
        assert_eq!(order(None), [1.0, 2.0]);
    }

    #[test]
    fn a_recorded_position_scales_then_moves_to_its_monitor() {
        let at = |scale: f64| Coordinates {
            scale,
            ..Default::default()
        };
        assert_eq!(at(1.0).on_desktop((10, 20), 1.0, (1920, 0)), (1930, 20));
        assert_eq!(at(1.25).on_desktop((10, 20), 2.5, (1920, 5)), (1940, 45));
        assert_eq!(
            at(0.0).on_desktop((10, 20), 2.0, (0, 0)),
            (20, 40),
            "a scale that is none counts as 1"
        );
    }
}
