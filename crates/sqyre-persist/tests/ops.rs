//! An op exists only for what its kind allows, an update only for a value
//! a form edits, and a preview only one at a time: each case is a change
//! that does not compile, with the message it gives.

#[test]
fn ops_a_kind_does_not_allow_do_not_compile() {
    trybuild::TestCases::new().compile_fail("tests/ops/*.rs");
}
