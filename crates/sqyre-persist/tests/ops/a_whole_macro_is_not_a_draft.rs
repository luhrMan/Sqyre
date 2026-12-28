use sqyre_domain::Macro;
use sqyre_persist::{Draft, Op};

fn save(draft: Draft<Macro>) -> Op {
    Op::update(draft)
}

fn main() {}
