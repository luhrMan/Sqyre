//! A run takes only a macro the library checked: each case is a run that
//! does not compile, with the message it gives.

#[test]
fn a_run_of_an_unchecked_macro_does_not_compile() {
    trybuild::TestCases::new().compile_fail("tests/run/*.rs");
}
