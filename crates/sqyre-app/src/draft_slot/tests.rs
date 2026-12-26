//! Tests of one form's unsaved edits as the library changes under them.

use sqyre_domain::{kind, EntityId, MacroMeta, TagName};
use sqyre_persist::Op;
use sqyre_ui::Path;

use super::DraftSlot;
use crate::test_support::{app_with_macro, tagged_macro};
use crate::SqyreApp;

/// Farm's settings open in a slot of their own, tagged "night" there.
fn edited() -> (
    SqyreApp,
    tempfile::TempDir,
    EntityId<kind::Macro>,
    DraftSlot<MacroMeta>,
) {
    let (app, dir, farm, _) = app_with_macro();
    let mut slot = DraftSlot::default();
    assert!(slot.open(app.core.library.handle.library(), farm));
    assert!(!slot.is_dirty(), "clean when it opens");
    tag(&mut slot, "night");
    assert!(slot.is_dirty());
    (app, dir, farm, slot)
}

fn tag(slot: &mut DraftSlot<MacroMeta>, name: &str) {
    slot.get_mut().expect("open").value.tags = vec![TagName::new(name)];
    slot.measure();
}

fn tags(slot: &DraftSlot<MacroMeta>) -> Vec<&str> {
    let draft = slot.get().expect("open");
    draft.value.tags.iter().map(TagName::as_str).collect()
}

/// Save Farm's settings with one tag, from outside the slot.
fn save_elsewhere(app: &mut SqyreApp, farm: EntityId<kind::Macro>, name: &str) {
    let library = app.core.library.handle.library();
    let target = library.target::<kind::Macro>(farm).expect("Farm");
    let mut draft = library.draft::<MacroMeta>(target).expect("settings");
    draft.value.tags = vec![TagName::new(name)];
    assert!(app.core.commit(vec![Op::update(draft)], &Path::root()));
}

#[test]
fn opening_the_same_entity_keeps_its_edits_and_another_drops_them() {
    let (mut app, _dir, farm, mut slot) = edited();
    assert!(slot.open(app.core.library.handle.library(), farm));
    assert_eq!(tags(&slot), ["night"]);
    tagged_macro(&mut app, "Mine", &["day"]);
    let library = app.core.library.handle.library();
    let mine = library.macros().id(&sqyre_domain::NameKey::of("Mine"));
    assert!(slot.open(library, mine.expect("Mine")));
    assert_eq!(tags(&slot), ["day"]);
    assert!(!slot.is_dirty());
    slot.clear();
    assert!(slot.get().is_none() && !slot.is_dirty());
}

#[test]
fn dirty_follows_the_written_value() {
    let (mut app, _dir, farm, _) = edited();
    save_elsewhere(&mut app, farm, "night");
    let mut slot = DraftSlot::default();
    slot.open(app.core.library.handle.library(), farm);
    tag(&mut slot, "Night");
    assert!(slot.is_dirty(), "a change of case alone is an edit");
    tag(&mut slot, "night");
    assert!(!slot.is_dirty(), "undone by hand, it is not");
}

#[test]
fn rebasing_keeps_the_edits_over_the_new_value() {
    let (mut app, _dir, farm, mut slot) = edited();
    tagged_macro(&mut app, "Mine", &[]);
    let rebased = slot.rebase(app.core.library.handle.library());
    assert!(!rebased, "another entity's change is not this one's");
    save_elsewhere(&mut app, farm, "day");
    assert!(slot.rebase(app.core.library.handle.library()));
    assert_eq!(tags(&slot), ["night"]);
    assert!(slot.is_dirty());
    save_elsewhere(&mut app, farm, "night");
    assert!(slot.rebase(app.core.library.handle.library()));
    assert!(!slot.is_dirty(), "the library caught up with the edits");
}

#[test]
fn a_draft_without_edits_follows_the_library() {
    let (mut app, _dir, farm, _) = edited();
    let mut slot = DraftSlot::default();
    slot.open(app.core.library.handle.library(), farm);
    save_elsewhere(&mut app, farm, "day");
    let library = app.core.library.handle.library();
    assert!(!slot.rebase(library), "no edits to warn about");
    assert_eq!(tags(&slot), ["day"]);
    assert!(!slot.is_dirty());
}

#[test]
fn a_deleted_entity_takes_its_draft_along() {
    let (mut app, _dir, farm, mut slot) = edited();
    let library = app.core.library.handle.library();
    let target = library.target::<kind::Macro>(farm).expect("Farm");
    assert!(app.core.commit(vec![Op::delete(target)], &Path::root()));
    let library = app.core.library.handle.library();
    assert!(slot.is_gone_from(library));
    assert!(!slot.rebase(library), "nothing left to warn about");
    assert!(slot.get().is_none());
    assert!(!slot.open(library, farm), "and it does not open again");
}

#[test]
fn a_slot_knows_whose_draft_it_holds() {
    let (mut app, _dir, farm, mut slot) = edited();
    tagged_macro(&mut app, "Mine", &[]);
    let library = app.core.library.handle.library();
    let mine = library.macros().id(&sqyre_domain::NameKey::of("Mine"));
    assert!(slot.is_of(Some(farm)));
    assert!(!slot.is_of(mine) && !slot.is_of(None));
    assert!(!slot.is_gone_from(library));
    slot.clear();
    assert!(slot.is_of(None) && !slot.is_of(Some(farm)));
    assert!(!slot.is_gone_from(library), "nothing open, nothing gone");
}
