use sqyre_next_domain::{Fields, VarName};

#[derive(Debug, Fields)]
struct Store {
    /// Where the value goes.
    target: VarName,
}

impl sqyre_next_domain::Unused for Store {}

fn main() {
    let _ = <Store as Fields>::FIELDS;
}
