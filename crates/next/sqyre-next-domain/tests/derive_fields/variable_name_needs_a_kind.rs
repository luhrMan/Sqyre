use sqyre_next_domain::{Fields, VarName};

#[derive(Debug, Fields)]
struct Store {
    /// Where the value goes.
    target: VarName,
}

fn main() {
    let _ = <Store as Fields>::FIELDS;
}
