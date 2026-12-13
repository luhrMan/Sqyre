//! An op exists only for what its kind allows, and an update only for a
//! value a form edits: each case is a change that does not compile, with
//! the message it gives.

#[test]
fn ops_a_kind_does_not_allow_do_not_compile() {
    trybuild::TestCases::new().compile_fail("tests/ops/*.rs");
}
