//! Reading and writing one field of an action or a macro's settings by its
//! walk segments: references, keys and coordinates.

#[cfg(test)]
mod tests;

use sqyre_bridges::ClickTarget;
use sqyre_domain::{
    kind, Action, ColorSource, CoordRef, EntityKind, FieldMut, FieldRef, FieldSpec, Key, Visit,
};
use sqyre_ui::Segment;

/// A value picked for one field of an action's form, to write there: the
/// form is the action's or that of its type's default.
pub(crate) struct FieldEdit {
    /// The field's walk segments below the form.
    pub(crate) segments: Vec<Segment>,
    pub(crate) value: FieldValue,
}

pub(crate) enum FieldValue {
    /// A reference, as wire text.
    Ref(String),
    Keys(Vec<Key>),
    /// A point, a search area or a color, as wire text.
    Place(String),
}

impl FieldEdit {
    /// Write the value into `action`. Whether it has the field.
    pub(crate) fn write(&self, action: &mut Action) -> bool {
        match &self.value {
            FieldValue::Ref(wire) => set_ref_field(&mut action.kind, &self.segments, wire),
            FieldValue::Keys(chord) => set_key_field(&mut action.kind, &self.segments, chord),
            FieldValue::Place(wire) => set_coord_field(&mut action.kind, &self.segments, wire),
        }
    }
}

/// What `leaf` reads from the field at `segments` (the walk path below
/// `fields`' owner: field keys and row indexes). Of fields that share a key,
/// the first `leaf` reads something from.
fn at<T>(
    fields: &dyn Visit,
    segments: &[Segment],
    leaf: &dyn Fn(&'static FieldSpec, FieldRef<'_>) -> Option<T>,
) -> Option<T> {
    let (Segment::Field(key), rest) = segments.split_first()? else {
        return None;
    };
    let mut found = None;
    fields.visit(&mut |spec, value| {
        if found.is_some() || spec.key != *key {
            return;
        }
        found = match (value, rest) {
            (value, []) => leaf(spec, value),
            (FieldRef::Rows(rows), [Segment::Index(i), rest @ ..]) if *i < rows.len() => {
                at(rows.row(*i), rest, leaf)
            }
            (FieldRef::Keyed(rows), [Segment::Index(i), rest @ ..]) if *i < rows.len() => {
                at(rows.row(*i), rest, leaf)
            }
            (FieldRef::Nested(inner) | FieldRef::Toggle(Some(inner)), rest) => {
                at(inner, rest, leaf)
            }
            _ => None,
        };
    });
    found
}

/// [`at`] for writing: whether `leaf` wrote the field at `segments`.
fn at_mut(
    fields: &mut dyn Visit,
    segments: &[Segment],
    leaf: &dyn Fn(FieldMut<'_>) -> bool,
) -> bool {
    let Some((Segment::Field(key), rest)) = segments.split_first() else {
        return false;
    };
    let mut done = false;
    fields.visit_mut(&mut |spec, value| {
        if done || spec.key != *key {
            return;
        }
        done = match (value, rest) {
            (value, []) => leaf(value),
            (FieldMut::Rows(rows), [Segment::Index(i), rest @ ..]) if *i < rows.len() => {
                at_mut(rows.row_mut(*i), rest, leaf)
            }
            (FieldMut::Keyed(rows), [Segment::Index(i), rest @ ..]) if *i < rows.len() => {
                at_mut(rows.row_mut(*i), rest, leaf)
            }
            (FieldMut::Nested(inner), rest) => at_mut(inner, rest, leaf),
            (FieldMut::Toggle(toggled), rest) => toggled
                .on_mut()
                .is_some_and(|inner| at_mut(inner, rest, leaf)),
            _ => false,
        };
    });
    done
}

/// The value itself, or the one a field with alternatives holds.
fn held(value: FieldRef<'_>) -> FieldRef<'_> {
    match value {
        FieldRef::OneOf(chosen) => chosen.chosen().1,
        value => value,
    }
}

/// [`held`] for writing.
fn held_mut(value: FieldMut<'_>) -> FieldMut<'_> {
    match value {
        FieldMut::OneOf(chosen) => chosen.chosen_mut().1,
        value => value,
    }
}

/// The reference field at `segments` (the walk path below its
/// action: field keys and row indexes) in `fields`: its kind,
/// its form label and its current wire text, for the picker.
/// A reference among a field's alternatives is not one.
pub(crate) fn ref_field_at(
    fields: &dyn Visit,
    segments: &[Segment],
) -> Option<(EntityKind, &'static str, String)> {
    at(fields, segments, &|spec, value| match value {
        FieldRef::Ref(name, kind) => Some((kind, spec.label, name.to_string())),
        _ => None,
    })
}

/// Write `wire` into the reference field at `segments` in
/// `fields`. Returns whether the field was found.
fn set_ref_field(fields: &mut dyn Visit, segments: &[Segment], wire: &str) -> bool {
    at_mut(fields, segments, &|value| match value {
        FieldMut::Ref(mut name, _) => {
            name.set(wire.to_string());
            true
        }
        _ => false,
    })
}

/// Whether the field at `segments` in `fields` is a key field
/// (`Some(true)` single key, `Some(false)` chord list), for
/// the recorder's capture mode.
pub(crate) fn key_field_at(fields: &dyn Visit, segments: &[Segment]) -> Option<bool> {
    at(fields, segments, &|_, value| match held(value) {
        FieldRef::Key(_) | FieldRef::OptionalKey(_) => Some(true),
        FieldRef::Keys(_) => Some(false),
        _ => None,
    })
}

/// Write `chord` into the key field at `segments` in
/// `fields` (a single-key field takes its first key).
/// An empty chord clears a field that may be empty and is not
/// written to one that must hold a key.
pub(crate) fn set_key_field(fields: &mut dyn Visit, segments: &[Segment], chord: &[Key]) -> bool {
    at_mut(fields, segments, &|value| {
        match (held_mut(value), chord.first()) {
            (FieldMut::Key(slot), Some(key)) => *slot = *key,
            (FieldMut::OptionalKey(slot), key) => *slot = key.copied(),
            (FieldMut::Keys(slots), _) => *slots = chord.to_vec(),
            _ => return false,
        }
        true
    })
}

/// What a pick at `segments` in `fields` would take: a point,
/// an area or a color, by its field kind.
pub(crate) fn coord_target_at(fields: &dyn Visit, segments: &[Segment]) -> Option<ClickTarget> {
    at(fields, segments, &|_, value| match held(value) {
        FieldRef::Point(_) => Some(ClickTarget::Point),
        FieldRef::Area(_) => Some(ClickTarget::Area),
        FieldRef::Color(_) => Some(ClickTarget::Color),
        _ => None,
    })
}

/// The search area the field at `segments` in `fields` names.
pub(crate) fn area_field_at(
    fields: &dyn Visit,
    segments: &[Segment],
) -> Option<CoordRef<kind::SearchArea>> {
    at(fields, segments, &|_, value| match held(value) {
        FieldRef::Area(area) => Some(area.clone()),
        _ => None,
    })
}

/// Write `wire` into the coord/color field at `segments`.
fn set_coord_field(fields: &mut dyn Visit, segments: &[Segment], wire: &str) -> bool {
    at_mut(fields, segments, &|value| {
        match held_mut(value) {
            FieldMut::Point(slot) => *slot = CoordRef::parse(wire),
            FieldMut::Area(slot) => *slot = CoordRef::parse(wire),
            FieldMut::Color(slot) => *slot = ColorSource::parse(wire),
            _ => return false,
        }
        true
    })
}
