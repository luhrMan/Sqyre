use sqyre_domain::Fields;

#[derive(Fields)]
struct Bad {
    /// The name.
    #[field(place = Toolbar)]
    name: String,
}

impl sqyre_domain::Unused for Bad {}

fn main() {}
