//! Reading and writing one field of an action or a macro's settings by its
//! walk segments: references, keys and coordinates.

use sqyre_domain::{EntityKind, FieldMut, FieldRef};
use sqyre_ui::Segment;

/// The reference field at `segments` (the walk path below its
/// action: field keys and row indexes) in `fields`: its kind,
/// its form label and its current wire text, for the picker.
pub(crate) fn ref_field_at(
    fields: &dyn sqyre_domain::Visit,
    segments: &[Segment],
) -> Option<(EntityKind, &'static str, String)> {
    let (first, rest) = segments.split_first()?;
    let Segment::Field(key) = first else {
        return None;
    };
    let mut found: Option<(EntityKind, &'static str, String)> = None;
    fields.visit(&mut |spec, value| {
        if found.is_some() || spec.key != *key {
            return;
        }
        if rest.is_empty() {
            if let FieldRef::Ref(name, kind) = value {
                found = Some((kind, spec.label, name.to_string()));
            }
            return;
        }
        match value {
            FieldRef::Rows(rows) => {
                if let Some(Segment::Index(i)) = rest.first() {
                    if *i < rows.len() {
                        found = ref_field_at(rows.row(*i), &rest[1..]);
                    }
                }
            }
            FieldRef::Keyed(rows) => {
                if let Some(Segment::Index(i)) = rest.first() {
                    if *i < rows.len() {
                        found = ref_field_at(rows.row(*i), &rest[1..]);
                    }
                }
            }
            FieldRef::Nested(inner) => {
                found = ref_field_at(inner, rest);
            }
            FieldRef::Toggle(Some(inner)) => {
                found = ref_field_at(inner, rest);
            }
            _ => {}
        }
    });
    found
}

/// Write `wire` into the reference field at `segments` in
/// `fields`. Returns whether the field was found.
pub(crate) fn set_ref_field(
    fields: &mut dyn sqyre_domain::Visit,
    segments: &[Segment],
    wire: &str,
) -> bool {
    let Some((first, rest)) = segments.split_first() else {
        return false;
    };
    let Segment::Field(key) = first else {
        return false;
    };
    let mut done = false;
    fields.visit_mut(&mut |spec, value| {
        if done || spec.key != *key {
            return;
        }
        if rest.is_empty() {
            if let FieldMut::Ref(mut name, _) = value {
                name.set(wire.to_string());
                done = true;
            }
            return;
        }
        match value {
            FieldMut::Rows(rows) => {
                if let Some(Segment::Index(i)) = rest.first() {
                    let i = *i;
                    if i < rows.len() {
                        done = set_ref_field(rows.row_mut(i), &rest[1..], wire);
                    }
                }
            }
            FieldMut::Keyed(rows) => {
                if let Some(Segment::Index(i)) = rest.first() {
                    let i = *i;
                    if i < rows.len() {
                        done = set_ref_field(rows.row_mut(i), &rest[1..], wire);
                    }
                }
            }
            FieldMut::Nested(inner) => {
                done = set_ref_field(inner, rest, wire);
            }
            FieldMut::Toggle(toggled) => {
                if let Some(inner) = toggled.on_mut() {
                    done = set_ref_field(inner, rest, wire);
                }
            }
            _ => {}
        }
    });
    done
}

/// Whether the field at `segments` in `fields` is a key field
/// (`Some(true)` single key, `Some(false)` chord list), for
/// the recorder's capture mode.
pub(crate) fn key_field_at(fields: &dyn sqyre_domain::Visit, segments: &[Segment]) -> Option<bool> {
    let (first, rest) = segments.split_first()?;
    let Segment::Field(key) = first else {
        return None;
    };
    let mut found: Option<bool> = None;
    fields.visit(&mut |spec, value| {
        if found.is_some() || spec.key != *key {
            return;
        }
        if rest.is_empty() {
            found = match value {
                FieldRef::Key(_) | FieldRef::OptionalKey(_) => Some(true),
                FieldRef::Keys(_) => Some(false),
                FieldRef::OneOf(chosen) => match chosen.chosen().1 {
                    FieldRef::Key(_) | FieldRef::OptionalKey(_) => Some(true),
                    FieldRef::Keys(_) => Some(false),
                    _ => None,
                },
                _ => None,
            };
            return;
        }
        match value {
            FieldRef::Rows(rows) => {
                if let Some(Segment::Index(i)) = rest.first() {
                    if *i < rows.len() {
                        found = key_field_at(rows.row(*i), &rest[1..]);
                    }
                }
            }
            FieldRef::Keyed(rows) => {
                if let Some(Segment::Index(i)) = rest.first() {
                    if *i < rows.len() {
                        found = key_field_at(rows.row(*i), &rest[1..]);
                    }
                }
            }
            FieldRef::Nested(inner) => {
                found = key_field_at(inner, rest);
            }
            FieldRef::Toggle(Some(inner)) => {
                found = key_field_at(inner, rest);
            }
            FieldRef::OneOf(chosen) => {
                let _ = chosen;
            }
            _ => {}
        }
    });
    found
}

/// Write `chord` into the key field at `segments` in
/// `fields` (a single-key field takes its first key).
pub(crate) fn set_key_field(
    fields: &mut dyn sqyre_domain::Visit,
    segments: &[Segment],
    chord: &[sqyre_domain::Key],
) -> bool {
    let Some((first, rest)) = segments.split_first() else {
        return false;
    };
    let Segment::Field(key) = first else {
        return false;
    };
    let mut done = false;
    fields.visit_mut(&mut |spec, value| {
        if done || spec.key != *key {
            return;
        }
        if rest.is_empty() {
            match value {
                FieldMut::Key(slot) => {
                    if let Some(key) = chord.first() {
                        *slot = *key;
                        done = true;
                    }
                }
                FieldMut::OptionalKey(slot) => {
                    *slot = chord.first().copied();
                    done = true;
                }
                FieldMut::Keys(slots) => {
                    slots.clear();
                    slots.extend_from_slice(chord);
                    done = true;
                }
                FieldMut::OneOf(chosen) => {
                    let (_alt_spec, alt) = chosen.chosen_mut();
                    match alt {
                        FieldMut::Key(slot) => {
                            if let Some(key) = chord.first() {
                                *slot = *key;
                                done = true;
                            }
                        }
                        FieldMut::OptionalKey(slot) => {
                            *slot = chord.first().copied();
                            done = true;
                        }
                        FieldMut::Keys(slots) => {
                            slots.clear();
                            slots.extend_from_slice(chord);
                            done = true;
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
            return;
        }
        match value {
            FieldMut::Rows(rows) => {
                if let Some(Segment::Index(i)) = rest.first() {
                    let i = *i;
                    if i < rows.len() {
                        done = set_key_field(rows.row_mut(i), &rest[1..], chord);
                    }
                }
            }
            FieldMut::Keyed(rows) => {
                if let Some(Segment::Index(i)) = rest.first() {
                    let i = *i;
                    if i < rows.len() {
                        done = set_key_field(rows.row_mut(i), &rest[1..], chord);
                    }
                }
            }
            FieldMut::Nested(inner) => {
                done = set_key_field(inner, rest, chord);
            }
            FieldMut::Toggle(toggled) => {
                if let Some(inner) = toggled.on_mut() {
                    done = set_key_field(inner, rest, chord);
                }
            }
            _ => {}
        }
    });
    done
}

/// What a pick at `segments` in `fields` would take: a point,
/// an area or a color, by its field kind.
pub(crate) fn coord_target_at(
    fields: &dyn sqyre_domain::Visit,
    segments: &[Segment],
) -> Option<sqyre_bridges::ClickTarget> {
    use sqyre_bridges::ClickTarget;
    let (first, rest) = segments.split_first()?;
    let Segment::Field(key) = first else {
        return None;
    };
    let mut found: Option<ClickTarget> = None;
    fields.visit(&mut |spec, value| {
        if found.is_some() || spec.key != *key {
            return;
        }
        if rest.is_empty() {
            found = match value {
                FieldRef::Point(_) => Some(ClickTarget::Point),
                FieldRef::Area(_) => Some(ClickTarget::Area),
                FieldRef::Color(_) => Some(ClickTarget::Color),
                FieldRef::OneOf(chosen) => match chosen.chosen().1 {
                    FieldRef::Point(_) => Some(ClickTarget::Point),
                    FieldRef::Area(_) => Some(ClickTarget::Area),
                    FieldRef::Color(_) => Some(ClickTarget::Color),
                    _ => None,
                },
                _ => None,
            };
            return;
        }
        match value {
            FieldRef::Rows(rows) => {
                if let Some(Segment::Index(i)) = rest.first() {
                    if *i < rows.len() {
                        found = coord_target_at(rows.row(*i), &rest[1..]);
                    }
                }
            }
            FieldRef::Keyed(rows) => {
                if let Some(Segment::Index(i)) = rest.first() {
                    if *i < rows.len() {
                        found = coord_target_at(rows.row(*i), &rest[1..]);
                    }
                }
            }
            FieldRef::Nested(inner) => {
                found = coord_target_at(inner, rest);
            }
            FieldRef::Toggle(Some(inner)) => {
                found = coord_target_at(inner, rest);
            }
            _ => {}
        }
    });
    found
}

/// Write `wire` into the coord/color field at `segments`.
pub(crate) fn set_coord_field(
    fields: &mut dyn sqyre_domain::Visit,
    segments: &[Segment],
    wire: &str,
) -> bool {
    let Some((first, rest)) = segments.split_first() else {
        return false;
    };
    let Segment::Field(key) = first else {
        return false;
    };
    let mut done = false;
    fields.visit_mut(&mut |spec, value| {
        if done || spec.key != *key {
            return;
        }
        if rest.is_empty() {
            match value {
                FieldMut::Point(slot) => {
                    *slot = sqyre_domain::CoordRef::parse(wire);
                    done = true;
                }
                FieldMut::Area(slot) => {
                    *slot = sqyre_domain::CoordRef::parse(wire);
                    done = true;
                }
                FieldMut::Color(slot) => {
                    *slot = sqyre_domain::ColorSource::parse(wire);
                    done = true;
                }
                FieldMut::OneOf(chosen) => {
                    let (_alt_spec, alt) = chosen.chosen_mut();
                    match alt {
                        FieldMut::Point(slot) => {
                            *slot = sqyre_domain::CoordRef::parse(wire);
                            done = true;
                        }
                        FieldMut::Area(slot) => {
                            *slot = sqyre_domain::CoordRef::parse(wire);
                            done = true;
                        }
                        FieldMut::Color(slot) => {
                            *slot = sqyre_domain::ColorSource::parse(wire);
                            done = true;
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
            return;
        }
        match value {
            FieldMut::Rows(rows) => {
                if let Some(Segment::Index(i)) = rest.first() {
                    let i = *i;
                    if i < rows.len() {
                        done = set_coord_field(rows.row_mut(i), &rest[1..], wire);
                    }
                }
            }
            FieldMut::Keyed(rows) => {
                if let Some(Segment::Index(i)) = rest.first() {
                    let i = *i;
                    if i < rows.len() {
                        done = set_coord_field(rows.row_mut(i), &rest[1..], wire);
                    }
                }
            }
            FieldMut::Nested(inner) => {
                done = set_coord_field(inner, rest, wire);
            }
            FieldMut::Toggle(toggled) => {
                if let Some(inner) = toggled.on_mut() {
                    done = set_coord_field(inner, rest, wire);
                }
            }
            _ => {}
        }
    });
    done
}
