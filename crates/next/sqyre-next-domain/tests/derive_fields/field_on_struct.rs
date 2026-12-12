use sqyre_next_domain::Fields;

#[derive(Debug, Fields)]
#[field(needed)]
struct Blur {
    /// How strongly the image is blurred.
    radius: i32,
}

fn main() {}
