use sqyre_next_domain::Macro;
use sqyre_next_persist::{Draft, Op};

fn save(draft: Draft<Macro>) -> Op {
    Op::update(draft)
}

fn main() {}
