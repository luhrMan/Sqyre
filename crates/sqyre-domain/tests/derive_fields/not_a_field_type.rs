use sqyre_domain::Fields;

#[derive(Debug, Fields)]
struct Timer {
    /// How long to wait.
    wait: std::time::Duration,
}

impl sqyre_domain::Unused for Timer {}

fn main() {}
