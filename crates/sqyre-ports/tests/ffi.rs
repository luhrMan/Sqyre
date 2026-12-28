//! The FFI guard. In a process of its own: a contained panic is written to the
//! diagnostics log, which `diag`'s own tests read line by line.

use sqyre_ports::catch_ffi;

#[test]
fn a_panic_in_a_callback_becomes_its_fallback() {
    assert_eq!(catch_ffi("test.fine", 0, || 7), 7);
    assert_eq!(catch_ffi("test.panics", 1, || panic!("contained")), 1);
}
