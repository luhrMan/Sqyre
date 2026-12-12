use sqyre_next_domain::Fields;

#[derive(Debug, Fields)]
struct Timer {
    /// How long to wait.
    wait: std::time::Duration,
}

impl sqyre_next_domain::Unused for Timer {}

fn main() {}
