use sqyre_next_domain::{kind, EntityName, Fields};

#[derive(Debug, Fields)]
struct Store {
    /// Where the value goes.
    #[field(kind = Text, output = Output)]
    target: EntityName<kind::Variable>,
}

fn main() {}
