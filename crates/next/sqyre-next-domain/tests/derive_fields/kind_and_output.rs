use sqyre_next_domain::{Fields, VarName};

#[derive(Debug, Fields)]
struct Store {
    /// Where the value goes.
    #[field(kind = Text, output = Output)]
    target: VarName,
}

fn main() {}
