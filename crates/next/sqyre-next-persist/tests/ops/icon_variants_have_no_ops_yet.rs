use sqyre_next_domain::{kind, EntityName};
use sqyre_next_persist::{Op, Target};

fn rename(variant: Target<kind::Variant>) -> Op {
    Op::rename(variant, EntityName::new("Gold"), None)
}

fn main() {}
