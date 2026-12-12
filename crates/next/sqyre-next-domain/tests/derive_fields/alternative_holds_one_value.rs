use sqyre_next_domain::Fields;

#[derive(Debug, Fields)]
enum Input {
    /// A key.
    Key(sqyre_next_domain::Key),
    /// Nothing at all.
    Nothing,
}

fn main() {}
