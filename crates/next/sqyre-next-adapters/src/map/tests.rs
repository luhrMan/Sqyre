use super::*;

#[test]
fn a_kept_error_is_the_port_errors_source() {
    let cause = cause(std::io::Error::other("kept"));
    assert_eq!(cause.to_string(), "kept");
}
