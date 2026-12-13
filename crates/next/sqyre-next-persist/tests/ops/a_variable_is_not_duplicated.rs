use sqyre_next_domain::kind;
use sqyre_next_persist::{Op, Target};

fn duplicate(variable: Target<kind::Variable>) -> Op {
    Op::duplicate(variable)
}

fn main() {}
