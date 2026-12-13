use sqyre_next_domain::Fields;

#[derive(Fields)]
struct Bad {
    /// The name.
    #[field(place = Toolbar)]
    name: String,
}

impl sqyre_next_domain::Unused for Bad {}

fn main() {}
