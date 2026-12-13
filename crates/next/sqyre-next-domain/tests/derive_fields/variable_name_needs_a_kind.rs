use sqyre_next_domain::{kind, EntityName, Fields};

#[derive(Debug, Fields)]
struct Store {
    /// Where the value goes.
    target: EntityName<kind::Variable>,
}

impl sqyre_next_domain::Unused for Store {}

fn main() {
    let _ = <Store as Fields>::FIELDS;
}
