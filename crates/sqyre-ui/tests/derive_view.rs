//! `#[derive(View)]` messages and the cross-rejections with
//! `#[derive(Fields)]`, pinned by trybuild (the derive's own messages
//! only, and the bound a side panel puts on its view).

#[test]
fn derive_view_messages() {
    let t = trybuild::TestCases::new();
    t.pass("tests/derive_view/view_positive.rs");
    t.compile_fail("tests/derive_view/view_rejects_kind.rs");
    t.compile_fail("tests/derive_view/view_rejects_bad_place.rs");
    t.compile_fail("tests/derive_view/view_rejects_duplicate_place.rs");
    t.compile_fail("tests/derive_view/view_rejects_side_without_strip.rs");
    t.compile_fail("tests/derive_view/fields_rejects_place.rs");
}
