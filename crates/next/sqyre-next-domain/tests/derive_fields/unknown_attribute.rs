use sqyre_next_domain::Fields;

#[derive(Debug, Fields)]
struct Blur {
    /// How strongly the image is blurred.
    #[field(colour)]
    radius: i32,
}

fn main() {}
