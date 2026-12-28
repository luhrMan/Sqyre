use sqyre_domain::Fields;

#[derive(Debug, Fields)]
enum Input {
    /// A key.
    Key(sqyre_domain::Key),
    /// Nothing at all.
    Nothing,
}

fn main() {}
