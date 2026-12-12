use sqyre_next_domain::Fields;

#[derive(Debug, Fields)]
struct Store {
    /// Where the value goes.
    target: String,
}

fn main() {
    let _ = <Store as Fields>::FIELDS;
}
