use sqyre_domain::{kind, EntityName};
use sqyre_persist::{Op, Target};

fn rename(button: Target<kind::OverlayButton>) -> Op {
    Op::rename(button, EntityName::new("Farm"), None)
}

fn main() {}
