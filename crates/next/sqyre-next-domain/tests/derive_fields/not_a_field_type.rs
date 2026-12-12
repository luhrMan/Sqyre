use sqyre_next_domain::Fields;

#[derive(Debug, Fields)]
struct Timer {
    /// How long to wait.
    wait: std::time::Duration,
}

fn main() {}
