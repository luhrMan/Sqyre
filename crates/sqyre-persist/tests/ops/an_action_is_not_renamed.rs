use sqyre_domain::{kind, EntityName};
use sqyre_persist::{Op, Target};

fn rename(action: Target<kind::Action>) -> Op {
    Op::rename(action, EntityName::new("Click"), None)
}

fn main() {}
